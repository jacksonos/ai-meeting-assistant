import {
  createRequestAbort,
  type GenerateRequest,
  type LLMEvent,
  type LLMProvider,
} from "../llm.interface.ts";

export interface FakeLlmProviderOptions {
  chunks?: string[];
  delayMs?: number;
}

export class FakeLlmProvider implements LLMProvider {
  readonly id = "fake" as const;
  readonly isConfigured = true;
  private readonly chunks: string[];
  private readonly delayMs: number;
  private readonly controllers = new Map<string, AbortController>();

  constructor(options: FakeLlmProviderOptions = {}) {
    this.chunks = options.chunks ?? ["Respuesta ", "simulada ", "del gateway."];
    this.delayMs = options.delayMs ?? 0;
  }

  async *generate(input: GenerateRequest): AsyncIterable<LLMEvent> {
    const { controller, cleanup } = createRequestAbort(
      this.controllers,
      input.requestId,
      input.signal,
    );
    const startedAt = performance.now();
    let ttftMs: number | undefined;
    let fullText = "";

    try {
      for (const chunk of this.chunks) {
        if (controller.signal.aborted) return;
        if (this.delayMs > 0) {
          await new Promise((resolve) => setTimeout(resolve, this.delayMs));
          if (controller.signal.aborted) return;
        }
        if (ttftMs === undefined) {
          ttftMs = performance.now() - startedAt;
        }
        fullText += chunk;
        yield { type: "delta", text: chunk };
      }

      const totalMs = performance.now() - startedAt;
      yield {
        type: "completed",
        text: fullText,
        usage: { inputTokens: 32, outputTokens: this.chunks.length * 4 },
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
