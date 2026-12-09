import type { LlmProviderId, ModelInfo, ModelProfile } from "@copilot/contracts";
import type { GatewayConfig } from "../../config.ts";
import type { LatencyTracker } from "../../infrastructure/logging/latency-metrics.ts";
import type { GenerateRequest, LLMEvent, LLMProvider } from "../../providers/llm/llm.interface.ts";
import type { UsageService } from "../usage/service.ts";

export interface ModelRoute {
  provider: LlmProviderId;
  model: string;
  profile: ModelProfile;
}

export interface RoutedGenerateInput extends Omit<GenerateRequest, "model"> {
  subject: string;
  profile: ModelProfile;
  customProvider?: LlmProviderId | undefined;
  customModel?: string | undefined;
}

export class LlmRouter {
  private readonly providers = new Map<LlmProviderId, LLMProvider>();
  private readonly routes: ModelRoute[];
  private readonly defaultProvider: LlmProviderId;
  private readonly usage: UsageService | undefined;
  private readonly latency: LatencyTracker | undefined;
  private readonly activeRequests = new Map<string, LLMProvider>();

  constructor(
    providers: LLMProvider[],
    config: GatewayConfig,
    usage?: UsageService,
    latency?: LatencyTracker,
  ) {
    for (const p of providers) {
      this.providers.set(p.id, p);
    }
    this.defaultProvider = config.llmDefaultProvider;
    this.usage = usage;
    this.latency = latency;
    this.routes = [
      { provider: "openai", model: config.modelUltraFast, profile: "ultra_fast" },
      { provider: "openai", model: config.modelBalanced, profile: "balanced" },
      { provider: "openai", model: config.modelAdvanced, profile: "advanced" },
      { provider: "anthropic", model: config.anthropicModelUltraFast, profile: "ultra_fast" },
      { provider: "anthropic", model: config.anthropicModelBalanced, profile: "balanced" },
      { provider: "anthropic", model: config.anthropicModelAdvanced, profile: "advanced" },
      { provider: "gemini", model: config.geminiModelUltraFast, profile: "ultra_fast" },
      { provider: "gemini", model: config.geminiModelBalanced, profile: "balanced" },
      { provider: "gemini", model: config.geminiModelAdvanced, profile: "advanced" },
    ];
    if (this.providers.has("fake")) {
      this.routes.push({ provider: "fake", model: "fake-model", profile: "ultra_fast" });
    }
  }

  listModels(): ModelInfo[] {
    return this.routes.map((r) => ({
      id: `${r.provider}:${r.model}`,
      provider: r.provider,
      model: r.model,
      profile: r.profile,
      available: this.providers.get(r.provider)?.isConfigured ?? false,
    }));
  }

  resolveCandidates(
    profile: ModelProfile,
    customProvider?: LlmProviderId,
    customModel?: string,
  ): ModelRoute[] {
    if (profile === "custom" && customProvider && customModel) {
      return [{ provider: customProvider, model: customModel, profile: "custom" }];
    }
    const matching = this.routes.filter((r) => r.profile === profile);
    const preferred = matching.filter((r) => r.provider === this.defaultProvider);
    const others = matching.filter((r) => r.provider !== this.defaultProvider);
    return [...preferred, ...others];
  }

  async *generate(input: RoutedGenerateInput): AsyncIterable<LLMEvent> {
    const candidates = this.resolveCandidates(
      input.profile,
      input.customProvider,
      input.customModel,
    );

    const configured = candidates.filter(
      (c) => this.providers.get(c.provider)?.isConfigured ?? false,
    );
    if (configured.length === 0) {
      yield {
        type: "error",
        code: "PROVIDER_NOT_CONFIGURED",
        message: "No configured LLM provider is available for the requested profile",
        retryable: false,
      };
      return;
    }

    let lastError: LLMEvent | undefined;
    for (const candidate of configured) {
      const provider = this.providers.get(candidate.provider)!;
      this.activeRequests.set(input.requestId, provider);
      let emittedDelta = false;
      let retryNext = false;

      try {
        for await (const ev of provider.generate({
          requestId: input.requestId,
          model: candidate.model,
          systemPrompt: input.systemPrompt,
          messages: input.messages,
          maxTokens: input.maxTokens,
          temperature: input.temperature,
          signal: input.signal,
        })) {
          if (ev.type === "delta") {
            emittedDelta = true;
            yield ev;
          } else if (ev.type === "completed") {
            this.latency?.record("llmTtft", ev.ttftMs);
            this.latency?.record("llmTotal", ev.totalMs);
            this.usage?.recordLlmUsage(
              input.subject,
              candidate.model,
              ev.usage.inputTokens,
              ev.usage.outputTokens,
            );
            yield ev;
            return;
          } else if (ev.type === "error") {
            lastError = ev;
            if (!emittedDelta && ev.retryable) {
              retryNext = true;
              break;
            }
            yield ev;
            return;
          }
        }
      } finally {
        this.activeRequests.delete(input.requestId);
      }

      if (!retryNext) {
        return;
      }
    }

    if (lastError) {
      yield lastError;
    }
  }

  async cancel(requestId: string): Promise<void> {
    const provider = this.activeRequests.get(requestId);
    if (provider) {
      await provider.cancel(requestId);
    }
  }
}
