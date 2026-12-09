import Fastify, { type FastifyInstance, type FastifyServerOptions } from "fastify";
import { loadConfig, type GatewayConfig } from "./config.ts";
import { LatencyTracker } from "./infrastructure/logging/latency-metrics.ts";
import { EnvCredentialStore, type CredentialStore } from "./infrastructure/security/credentials.ts";
import { SlidingWindowRateLimiter } from "./infrastructure/security/rate-limiter.ts";
import {
  RealtimeHub,
  registerRealtimeGateway,
  type TranscriptListener,
} from "./infrastructure/websocket/realtime-gateway.ts";
import { AuthService } from "./modules/authentication/auth-service.ts";
import { registerAuthRoutes } from "./modules/authentication/routes.ts";
import { registerKnowledgeRoutes, UserKnowledgeStore } from "./modules/context/knowledge-store.ts";
import { LlmRouter } from "./modules/llm-router/router.ts";
import { registerModelRoutes } from "./modules/llm-router/routes.ts";
import { registerSessionRoutes } from "./modules/sessions/routes.ts";
import { SessionStore } from "./modules/sessions/store.ts";
import { QuestionDetector } from "./modules/suggestions/question-detector.ts";
import { registerSuggestionRoutes } from "./modules/suggestions/routes.ts";
import { SuggestionService } from "./modules/suggestions/service.ts";
import { registerTranscriptionRoutes } from "./modules/transcription/routes.ts";
import { TranscriptionTokenService } from "./modules/transcription/service.ts";
import { registerUsageRoutes } from "./modules/usage/routes.ts";
import { UsageService } from "./modules/usage/service.ts";
import { AnthropicLlmProvider } from "./providers/llm/anthropic/anthropic-llm-provider.ts";
import { FakeLlmProvider } from "./providers/llm/fake/fake-llm-provider.ts";
import { GeminiLlmProvider } from "./providers/llm/gemini/gemini-llm-provider.ts";
import type { LLMProvider } from "./providers/llm/llm.interface.ts";
import { OpenAiLlmProvider } from "./providers/llm/openai/openai-llm-provider.ts";
import { FakeTranscriptionProvider } from "./providers/transcription/fake/fake-transcription-provider.ts";
import { GeminiTranscriptionProvider } from "./providers/transcription/gemini/gemini-transcription-provider.ts";
import { OpenAiTranscriptionProvider } from "./providers/transcription/openai/openai-transcription-provider.ts";
import type { TranscriptionTokenProvider } from "./providers/transcription/provider.interface.ts";

export interface HealthResponse {
  status: "ok";
  version: string;
}

export interface BuildAppOptions extends FastifyServerOptions {
  config?: Partial<GatewayConfig> | undefined;
  transcriptionProvider?: TranscriptionTokenProvider | undefined;
  llmProviders?: LLMProvider[] | undefined;
  onTranscript?: TranscriptListener | undefined;
  now?: (() => number) | undefined;
}

const VERSION = "0.1.0";

function createDefaultTranscriptionProvider(
  config: GatewayConfig,
  credentials: CredentialStore,
): TranscriptionTokenProvider {
  if (config.transcriptionProvider === "fake") {
    return new FakeTranscriptionProvider({
      endpoint: config.openaiRealtimeUrl,
      model: config.openaiTranscriptionModel,
      ttlSeconds: config.transcriptionTokenTtlSeconds,
    });
  }
  if (config.transcriptionProvider === "gemini") {
    return new GeminiTranscriptionProvider({
      apiKey: credentials.get("gemini"),
      baseUrl: config.geminiBaseUrl,
      apiVersion: config.geminiApiVersion,
      realtimeUrl: config.geminiRealtimeUrl,
      model: config.geminiTranscriptionModel,
      ttlSeconds: config.transcriptionTokenTtlSeconds,
    });
  }
  return new OpenAiTranscriptionProvider({
    apiKey: credentials.get("openai"),
    baseUrl: config.openaiBaseUrl,
    realtimeUrl: config.openaiRealtimeUrl,
    model: config.openaiTranscriptionModel,
    ttlSeconds: config.transcriptionTokenTtlSeconds,
  });
}

function createDefaultLlmProviders(
  config: GatewayConfig,
  credentials: CredentialStore,
): LLMProvider[] {
  const providers: LLMProvider[] = [
    new OpenAiLlmProvider({
      apiKey: credentials.get("openai"),
      baseUrl: config.openaiBaseUrl,
    }),
    new AnthropicLlmProvider({
      apiKey: credentials.get("anthropic"),
      baseUrl: config.anthropicBaseUrl,
    }),
    new GeminiLlmProvider({
      apiKey: credentials.get("gemini"),
      baseUrl: config.geminiBaseUrl,
      apiVersion: config.geminiApiVersion,
    }),
  ];
  if (config.llmDefaultProvider === "fake") {
    providers.push(new FakeLlmProvider());
  }
  return providers;
}

/**
 * Builds the HTTP + WebSocket app without listening, so tests can use `app.inject`.
 * See docs/01-architecture/cloud-gateway/overview.md.
 */
export function buildApp(options: BuildAppOptions = {}): FastifyInstance {
  const {
    config: configOverrides,
    transcriptionProvider,
    llmProviders,
    onTranscript,
    now,
    ...fastifyOptions
  } = options;

  const config: GatewayConfig = {
    ...loadConfig(),
    ...configOverrides,
  };

  // Fastify does not log request bodies by default; keep it that way and redact
  // auth headers (docs/03-security/security-privacy.md).
  const resolvedOptions: FastifyServerOptions = { ...fastifyOptions };
  if (fastifyOptions.logger && typeof fastifyOptions.logger === "object") {
    resolvedOptions.logger = {
      ...fastifyOptions.logger,
      redact: ["req.headers.authorization", "req.headers['x-api-key']"],
    };
  }

  const app = Fastify(resolvedOptions);

  const credentials = new EnvCredentialStore({
    openai: config.openaiApiKey,
    anthropic: config.anthropicApiKey,
    gemini: config.geminiApiKey,
    gatewayApiKey: config.authApiKey,
  });

  const latency = new LatencyTracker();
  const usageService = new UsageService(latency);
  const sessions = new SessionStore(now);
  const knowledge = new UserKnowledgeStore(now);
  const hub = new RealtimeHub();

  const authService = new AuthService({
    secret: config.authSecret,
    apiKey: credentials.get("gatewayApiKey"),
    ttlSeconds: config.authTokenTtlSeconds,
    now,
  });

  const asrProvider =
    transcriptionProvider ?? createDefaultTranscriptionProvider(config, credentials);
  const rateLimiter = new SlidingWindowRateLimiter(config.tokenRateLimitPerMinute, 60_000, now);
  const transcriptionService = new TranscriptionTokenService(
    asrProvider,
    rateLimiter,
    usageService,
    latency,
  );

  const router = new LlmRouter(
    llmProviders ?? createDefaultLlmProviders(config, credentials),
    config,
    usageService,
    latency,
  );

  const detector = new QuestionDetector({ latency, ...(now ? { now } : {}) });
  const suggestionService = new SuggestionService({
    sessions,
    knowledge,
    router,
    detector,
    hub,
    ...(now ? { now } : {}),
  });

  app.get("/health", async (): Promise<HealthResponse> => ({ status: "ok", version: VERSION }));
  registerAuthRoutes(app, authService);
  registerSessionRoutes(app, authService, sessions);
  registerModelRoutes(app, authService, router);
  registerTranscriptionRoutes(app, authService, transcriptionService);
  registerUsageRoutes(app, authService, usageService);
  registerKnowledgeRoutes(app, authService, knowledge);
  registerSuggestionRoutes(app, authService, suggestionService);
  registerRealtimeGateway(app, {
    authService,
    sessions,
    latency,
    hub,
    onTranscript: (subject, event) => {
      suggestionService.handleTranscriptEvent(subject, event);
      onTranscript?.(subject, event);
    },
  });

  return app;
}
