import {
  createRequestAbort,
  type GenerateRequest,
  type LLMEvent,
  type LLMProvider,
  type TokenUsage,
} from "../llm.interface.ts";
import { readSseStream } from "../sse-reader.ts";

const RETRYABLE_STATUSES: ReadonlySet<number> = new Set([500, 502, 503, 504]);
const RETRY_DELAYS_MS: readonly number[] = [400];

export interface GeminiLlmProviderOptions {
  apiKey?: string | undefined;
  baseUrl: string;
  apiVersion?: string | undefined;
  fetchImpl?: typeof fetch;
}

interface GeminiStreamPart {
  text?: string;
  thought?: boolean;
}

interface GeminiStreamChunk {
  candidates?: Array<{
    content?: {
      parts?: GeminiStreamPart[];
    };
  }>;
  usageMetadata?: {
    promptTokenCount?: number;
    candidatesTokenCount?: number;
  };
}

export class GeminiLlmProvider implements LLMProvider {
  readonly id = "gemini" as const;
  private readonly apiKey: string | undefined;
  private readonly baseUrl: string;
  private readonly apiVersion: string;
  private readonly fetchImpl: typeof fetch;
  private readonly controllers = new Map<string, AbortController>();

  constructor(options: GeminiLlmProviderOptions) {
    this.apiKey = options.apiKey;
    this.baseUrl = options.baseUrl.replace(/\/+$/, "");
    this.apiVersion = (options.apiVersion || "v1beta").replace(/^\/+|\/+$/g, "");
    this.fetchImpl = options.fetchImpl ?? fetch;
  }

  get isConfigured(): boolean {
    return typeof this.apiKey === "string" && this.apiKey.length > 0;
  }

  async *generate(input: GenerateRequest): AsyncIterable<LLMEvent> {
    if (!this.isConfigured) {
      yield {
        type: "error",
        code: "PROVIDER_NOT_CONFIGURED",
        message: "Gemini API key is not configured",
        retryable: false,
      };
      return;
    }

    const { controller, cleanup } = createRequestAbort(
      this.controllers,
      input.requestId,
      input.signal,
    );
    const startedAt = performance.now();
    let ttftMs: number | undefined;

    try {
      const contents = input.messages.map((message) => ({
        role: message.role === "assistant" ? "model" : "user",
        parts: [{ text: message.content }],
      }));

      const normalizedModel = input.model.replace(/^models\//, "");
      const url = `${this.baseUrl}/${this.apiVersion}/models/${encodeURIComponent(normalizedModel)}:streamGenerateContent?alt=sse`;

      const body: Record<string, unknown> = { contents };
      if (input.systemPrompt && input.systemPrompt.trim().length > 0) {
        body.systemInstruction = { parts: [{ text: input.systemPrompt.trim() }] };
      }
      if (input.maxTokens !== undefined || input.temperature !== undefined) {
        body.generationConfig = {
          ...(input.maxTokens !== undefined ? { maxOutputTokens: input.maxTokens } : {}),
          ...(input.temperature !== undefined ? { temperature: input.temperature } : {}),
        };
      }

      let response: Response;
      try {
        // Retry once on transient 5xx (e.g. 503 "model overloaded") before surfacing the error.
        for (let attempt = 0; ; attempt++) {
          response = await this.fetchImpl(url, {
            method: "POST",
            headers: {
              "x-goog-api-key": this.apiKey!,
              "Content-Type": "application/json",
            },
            body: JSON.stringify(body),
            signal: controller.signal,
          });
          if (attempt >= RETRY_DELAYS_MS.length || !RETRYABLE_STATUSES.has(response.status)) break;
          await response.body?.cancel().catch(() => undefined);
          await new Promise((resolve) => setTimeout(resolve, RETRY_DELAYS_MS[attempt]));
          if (controller.signal.aborted) return;
        }
      } catch {
        if (controller.signal.aborted) return;
        yield {
          type: "error",
          code: "UPSTREAM_ERROR",
          message: "Failed to reach Gemini streamGenerateContent endpoint",
          retryable: true,
        };
        return;
      }

      if (!response.ok || !response.body) {
        const detail = (await response.text().catch(() => "")).trim().slice(0, 300);
        yield {
          type: "error",
          code: "UPSTREAM_ERROR",
          message: `Gemini streamGenerateContent returned HTTP ${response.status}${detail ? `: ${detail}` : ""}`,
          retryable: response.status >= 500 || response.status === 429,
        };
        return;
      }

      let fullText = "";
      const usage: TokenUsage = { inputTokens: 0, outputTokens: 0 };

      for await (const frame of readSseStream(response.body)) {
        if (controller.signal.aborted) return;
        if (frame.data === "[DONE]") break;
        let parsed: GeminiStreamChunk;
        try {
          parsed = JSON.parse(frame.data) as GeminiStreamChunk;
        } catch {
          continue;
        }
        const parts = parsed.candidates?.[0]?.content?.parts ?? [];
        for (const part of parts) {
          if (part.thought === true) continue;
          if (typeof part.text === "string" && part.text.length > 0) {
            if (ttftMs === undefined) {
              ttftMs = performance.now() - startedAt;
            }
            fullText += part.text;
            yield { type: "delta", text: part.text };
          }
        }
        if (parsed.usageMetadata) {
          usage.inputTokens = parsed.usageMetadata.promptTokenCount ?? usage.inputTokens;
          usage.outputTokens = parsed.usageMetadata.candidatesTokenCount ?? usage.outputTokens;
        }
      }

      const totalMs = performance.now() - startedAt;
      yield {
        type: "completed",
        text: fullText,
        usage,
        ttftMs: ttftMs ?? totalMs,
        totalMs,
      };
    } finally {
      cleanup();
    }
  }

  async cancel(requestId: string): Promise<void> {
    this.controllers.get(requestId)?.abort();
  }
}
