import {
  createRequestAbort,
  type GenerateRequest,
  type LLMEvent,
  type LLMProvider,
  type TokenUsage,
} from "../llm.interface.ts";
import { readSseStream } from "../sse-reader.ts";

export interface AnthropicLlmProviderOptions {
  apiKey?: string | undefined;
  baseUrl: string;
  fetchImpl?: typeof fetch;
}

interface AnthropicStreamPayload {
  type?: string;
  message?: { usage?: { input_tokens?: number } };
  delta?: { type?: string; text?: string };
  usage?: { output_tokens?: number };
}

export class AnthropicLlmProvider implements LLMProvider {
  readonly id = "anthropic" as const;
  private readonly apiKey: string | undefined;
  private readonly baseUrl: string;
  private readonly fetchImpl: typeof fetch;
  private readonly controllers = new Map<string, AbortController>();

  constructor(options: AnthropicLlmProviderOptions) {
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
        message: "Anthropic API key is not configured",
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
      let response: Response;
      try {
        response = await this.fetchImpl(`${this.baseUrl}/v1/messages`, {
          method: "POST",
          headers: {
            "x-api-key": this.apiKey!,
            "anthropic-version": "2023-06-01",
            "Content-Type": "application/json",
          },
          body: JSON.stringify({
            model: input.model,
            max_tokens: input.maxTokens ?? 1024,
            stream: true,
            ...(input.systemPrompt ? { system: input.systemPrompt } : {}),
            ...(input.temperature !== undefined ? { temperature: input.temperature } : {}),
            messages: input.messages,
          }),
          signal: controller.signal,
        });
      } catch {
        if (controller.signal.aborted) return;
        yield {
          type: "error",
          code: "UPSTREAM_ERROR",
          message: "Failed to reach Anthropic messages endpoint",
          retryable: true,
        };
        return;
      }

      if (!response.ok || !response.body) {
        yield {
          type: "error",
          code: "UPSTREAM_ERROR",
          message: `Anthropic messages returned HTTP ${response.status}`,
          retryable: response.status >= 500 || response.status === 429,
        };
        return;
      }

      let fullText = "";
      const usage: TokenUsage = { inputTokens: 0, outputTokens: 0 };

      for await (const frame of readSseStream(response.body)) {
        if (controller.signal.aborted) return;
        let parsed: AnthropicStreamPayload;
        try {
          parsed = JSON.parse(frame.data) as AnthropicStreamPayload;
        } catch {
          continue;
        }
        const kind = frame.event ?? parsed.type;
        if (kind === "message_start" && parsed.message?.usage?.input_tokens !== undefined) {
          usage.inputTokens = parsed.message.usage.input_tokens;
        } else if (kind === "content_block_delta" && parsed.delta?.text) {
          if (ttftMs === undefined) {
            ttftMs = performance.now() - startedAt;
          }
          fullText += parsed.delta.text;
          yield { type: "delta", text: parsed.delta.text };
        } else if (kind === "message_delta" && parsed.usage?.output_tokens !== undefined) {
          usage.outputTokens = parsed.usage.output_tokens;
        } else if (kind === "message_stop") {
          break;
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
