import type { FastifyInstance } from "fastify";
import type { AuthService } from "../authentication/auth-service.ts";
import { requireAuth } from "../authentication/routes.ts";
import type { LlmRouter } from "./router.ts";

export function registerModelRoutes(
  app: FastifyInstance,
  authService: AuthService,
  router: LlmRouter,
): void {
  app.get("/v1/models", { preHandler: requireAuth(authService) }, async (_request, reply) => {
    return reply.code(200).send({ models: router.listModels() });
  });
}
