import type { FastifyInstance } from "fastify";
import type { AuthService } from "../authentication/auth-service.ts";
import { getAuthClaims, requireAuth } from "../authentication/routes.ts";
import type { UsageService } from "./service.ts";

export function registerUsageRoutes(
  app: FastifyInstance,
  authService: AuthService,
  usageService: UsageService,
): void {
  app.get("/v1/usage", { preHandler: requireAuth(authService) }, async (request, reply) => {
    const subject = getAuthClaims(request)?.sub ?? "unknown";
    return reply.code(200).send(usageService.getSummary(subject));
  });
}
