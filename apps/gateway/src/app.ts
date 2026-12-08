import Fastify, { type FastifyInstance, type FastifyServerOptions } from "fastify";
import { loadConfig, type GatewayConfig } from "./config.ts";
import { SlidingWindowRateLimiter } from "./infrastructure/security/rate-limiter.ts";
import { AuthService } from "./modules/authentication/auth-service.ts";
import { registerAuthRoutes } from "./modules/authentication/routes.ts";
import { registerTranscriptionRoutes } from "./modules/transcription/routes.ts";
import { TranscriptionTokenService } from "./modules/transcription/service.ts";
import { FakeTranscriptionProvider } from "./providers/transcription/fake/fake-transcription-provider.ts";
import { OpenAiTranscriptionProvider } from "./providers/transcription/openai/openai-transcription-provider.ts";
import type { TranscriptionTokenProvider } from "./providers/transcription/provider.interface.ts";

export interface HealthResponse {
  status: "ok";
  version: string;
}

export interface BuildAppOptions extends FastifyServerOptions {
  config?: Partial<GatewayConfig>;
  transcriptionProvider?: TranscriptionTokenProvider;
  now?: () => number;
}

const VERSION = "0.1.0";

function createDefaultProvider(config: GatewayConfig): TranscriptionTokenProvider {
  if (config.transcriptionProvider === "fake") {
    return new FakeTranscriptionProvider({
      endpoint: config.openaiRealtimeUrl,
      model: config.openaiTranscriptionModel,
      ttlSeconds: config.transcriptionTokenTtlSeconds,
    });
  }
  return new OpenAiTranscriptionProvider({
    apiKey: config.openaiApiKey,
    baseUrl: config.openaiBaseUrl,
    realtimeUrl: config.openaiRealtimeUrl,
    model: config.openaiTranscriptionModel,
    ttlSeconds: config.transcriptionTokenTtlSeconds,
  });
}

/**
 * Builds the HTTP app without listening, so tests can use `app.inject`.
 * Modules (sessions, transcription tokens, suggestions…) register here as
 * milestones land. See docs/01-architecture/cloud-gateway/overview.md.
 */
export function buildApp(options: BuildAppOptions = {}): FastifyInstance {
  const { config: configOverrides, transcriptionProvider, now, ...fastifyOptions } = options;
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

  const authService = new AuthService({
    secret: config.authSecret,
    apiKey: config.authApiKey,
    ttlSeconds: config.authTokenTtlSeconds,
    now,
  });

  const provider = transcriptionProvider ?? createDefaultProvider(config);
  const rateLimiter = new SlidingWindowRateLimiter(config.tokenRateLimitPerMinute, 60_000, now);
  const transcriptionService = new TranscriptionTokenService(provider, rateLimiter);

  app.get("/health", async (): Promise<HealthResponse> => ({ status: "ok", version: VERSION }));
  registerAuthRoutes(app, authService);
  registerTranscriptionRoutes(app, authService, transcriptionService);

  return app;
}
