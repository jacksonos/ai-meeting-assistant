import type { LlmProviderId } from "@copilot/contracts";

export interface LlmMessage {
  role: "user" | "assistant";
  content: string;
}

export interface TokenUsage {
  inputTokens: number;
  outputTokens: number;
}

export interface GenerateRequest {
  requestId: string;
  model: string;
  systemPrompt?: string | undefined;
  messages: LlmMessage[];
  maxTokens?: number | undefined;
  temperature?: number | undefined;
  signal?: AbortSignal | undefined;
}

export type LLMEvent =
  | { type: "delta"; text: string }
  | { type: "completed"; text: string; usage: TokenUsage; ttftMs: number; totalMs: number }
  | { type: "error"; code: string; message: string; retryable: boolean };

export interface LLMProvider {
  readonly id: LlmProviderId;
  readonly isConfigured: boolean;
  generate(input: GenerateRequest): AsyncIterable<LLMEvent>;
  cancel(requestId: string): Promise<void>;
}

export type LlmProviderErrorCode =
  | "PROVIDER_NOT_CONFIGURED"
  | "UPSTREAM_ERROR"
  | "CANCELLED";

export class LlmProviderError extends Error {
  readonly code: LlmProviderErrorCode;
  readonly retryable: boolean;

  constructor(code: LlmProviderErrorCode, message: string, retryable: boolean) {
    super(message);
    this.name = "LlmProviderError";
    this.code = code;
    this.retryable = retryable;
  }
}

/** Links an external AbortSignal to a per-request AbortController. */
export function createRequestAbort(
  controllers: Map<string, AbortController>,
  requestId: string,
  externalSignal?: AbortSignal,
): { controller: AbortController; cleanup: () => void } {
  const controller = new AbortController();
  controllers.set(requestId, controller);

  const onExternalAbort = () => controller.abort();
  if (externalSignal) {
    if (externalSignal.aborted) {
      controller.abort();
    } else {
      externalSignal.addEventListener("abort", onExternalAbort, { once: true });
    }
  }

  return {
    controller,
    cleanup: () => {
      controllers.delete(requestId);
      if (externalSignal) {
        externalSignal.removeEventListener("abort", onExternalAbort);
      }
    },
  };
}
