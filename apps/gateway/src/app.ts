import Fastify, { type FastifyInstance, type FastifyServerOptions } from "fastify";

export interface HealthResponse {
  status: "ok";
  version: string;
}

const VERSION = "0.1.0";

/**
 * Builds the HTTP app without listening, so tests can use `app.inject`.
 * Modules (sessions, transcription tokens, suggestions…) register here as
 * milestones land. See docs/01-architecture/cloud-gateway/overview.md.
 */
export function buildApp(options: FastifyServerOptions = {}): FastifyInstance {
  // Fastify does not log request bodies by default; keep it that way:
  // they may carry meeting content (docs/03-security/security-privacy.md).
  const app = Fastify(options);

  app.get("/health", async (): Promise<HealthResponse> => ({ status: "ok", version: VERSION }));

  return app;
}
