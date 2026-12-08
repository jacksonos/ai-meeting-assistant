import {
  createRequestAbort,
  type GenerateRequest,
  type LLMEvent,
  type LLMProvider,
  type TokenUsage,
} from "../llm.interface.ts";
import { readSseStream } from "../sse-reader.ts";

export interface OpenAiLlmProviderOptions {
  apiKey?: string | undefined;
  baseUrl: string;
  fetchImpl?: typeof fetch;
}

interface OpenAiStreamChunk {
  choices?: Array<{
    delta?: { content?: string };
  }>;
  usage?: {
    prompt_tokens?: number;
    completion_tokens?: number;
  };
}

export class OpenAiLlmProvider implements LLMProvider {
  readonly id = "openai" as const;
  private readonly apiKey: string | undefined;
  private readonly baseUrl: string;
  private readonly fetchImpl: typeof fetch;
  private readonly controllers = new Map<string, AbortController>();

  constructor(options: OpenAiLlmProviderOptions) {
    this.apiKey = options.apiKey;
    this.baseUrl = options.baseUrl.replace(/\/+$/, "");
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
        message: "OpenAI API key is not configured",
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
      const messages = input.systemPrompt
        ? [{ role: "system", content: input.systemPrompt }, ...input.messages]
        : input.messages;

      let response: Response;
      try {
        response = await this.fetchImpl(`${this.baseUrl}/v1/chat/completions`, {
          method: "POST",
          headers: {
            Authorization: `Bearer ${this.apiKey}`,
            "Content-Type": "application/json",
          },
          body: JSON.stringify({
            model: input.model,
            messages,
            stream: true,
            stream_options: { include_usage: true },
            ...(input.maxTokens !== undefined ? { max_tokens: input.maxTokens } : {}),
            ...(input.temperature !== undefined ? { temperature: input.temperature } : {}),
          }),
          signal: controller.signal,
        });
      } catch {
        if (controller.signal.aborted) return;
        yield {
          type: "error",
          code: "UPSTREAM_ERROR",
          message: "Failed to reach OpenAI chat completions endpoint",
          retryable: true,
        };
        return;
      }

      if (!response.ok || !response.body) {
        yield {
          type: "error",
          code: "UPSTREAM_ERROR",
          message: `OpenAI chat completions returned HTTP ${response.status}`,
          retryable: response.status >= 500 || response.status === 429,
        };
        return;
      }

      let fullText = "";
      const usage: TokenUsage = { inputTokens: 0, outputTokens: 0 };

      for await (const frame of readSseStream(response.body)) {
        if (controller.signal.aborted) return;
        if (frame.data === "[DONE]") break;
        let parsed: OpenAiStreamChunk;
        try {
          parsed = JSON.parse(frame.data) as OpenAiStreamChunk;
        } catch {
          continue;
        }
        const delta = parsed.choices?.[0]?.delta?.content;
        if (typeof delta === "string" && delta.length > 0) {
          if (ttftMs === undefined) {
            ttftMs = performance.now() - startedAt;
          }
          fullText += delta;
          yield { type: "delta", text: delta };
        }
        if (parsed.usage) {
          usage.inputTokens = parsed.usage.prompt_tokens ?? usage.inputTokens;
          usage.outputTokens = parsed.usage.completion_tokens ?? usage.outputTokens;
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
