import type { FastifyInstance, FastifyReply, FastifyRequest } from "fastify";
import type { SessionTokenClaims } from "../../infrastructure/security/hmac-token.ts";
import { AuthError, type AuthService } from "./auth-service.ts";

const authClaimsByRequest = new WeakMap<FastifyRequest, SessionTokenClaims>();

export function getAuthClaims(request: FastifyRequest): SessionTokenClaims | undefined {
  return authClaimsByRequest.get(request);
}

export function requireAuth(authService: AuthService) {
  return async (request: FastifyRequest, reply: FastifyReply): Promise<void> => {
    try {
      const header =
        typeof request.headers.authorization === "string"
          ? request.headers.authorization
          : undefined;
      const claims = authService.verifyAuthorizationHeader(header);
      authClaimsByRequest.set(request, claims);
    } catch (err) {
      if (err instanceof AuthError) {
        await reply.code(err.statusCode).send({ code: err.code, message: err.message });
        return;
      }
      throw err;
    }
  };
}

interface TokenBody {
  apiKey?: unknown;
  subject?: unknown;
}

export function registerAuthRoutes(app: FastifyInstance, authService: AuthService): void {
  app.post("/v1/auth/token", async (request, reply) => {
    const body = (request.body ?? {}) as TokenBody;
    const headerKey =
      typeof request.headers["x-api-key"] === "string" ? request.headers["x-api-key"] : undefined;
    const bodyKey = typeof body.apiKey === "string" ? body.apiKey : undefined;
    const subject = typeof body.subject === "string" ? body.subject : undefined;

    try {
      const issued = authService.issueToken(headerKey ?? bodyKey, subject);
      return reply.code(200).send(issued);
    } catch (err) {
      if (err instanceof AuthError) {
        return reply.code(err.statusCode).send({ code: err.code, message: err.message });
      }
      throw err;
    }
  });
}
