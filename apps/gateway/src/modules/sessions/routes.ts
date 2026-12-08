import type { FastifyInstance } from "fastify";
import type { AuthService } from "../authentication/auth-service.ts";
import { getAuthClaims, requireAuth } from "../authentication/routes.ts";
import type { SessionStore } from "./store.ts";

interface CreateSessionBody {
  id?: unknown;
}

export function registerSessionRoutes(
  app: FastifyInstance,
  authService: AuthService,
  sessions: SessionStore,
): void {
  const auth = requireAuth(authService);

  app.post("/v1/sessions", { preHandler: auth }, async (request, reply) => {
    const subject = getAuthClaims(request)?.sub ?? "unknown";
    const body = (request.body ?? {}) as CreateSessionBody;
    const requestedId = typeof body.id === "string" ? body.id : undefined;
    const created = sessions.create(subject, requestedId);
    return reply.code(201).send(created);
  });

  app.get<{ Params: { id: string } }>(
    "/v1/sessions/:id",
    { preHandler: auth },
    async (request, reply) => {
      const subject = getAuthClaims(request)?.sub ?? "unknown";
      const found = sessions.get(subject, request.params.id);
      if (!found) {
        return reply.code(404).send({ code: "NOT_FOUND", message: "Session not found" });
      }
      return reply.code(200).send(found);
    },
  );

  app.post<{ Params: { id: string } }>(
    "/v1/sessions/:id/finish",
    { preHandler: auth },
    async (request, reply) => {
      const subject = getAuthClaims(request)?.sub ?? "unknown";
      const finished = sessions.finish(subject, request.params.id);
      if (!finished) {
        return reply.code(404).send({ code: "NOT_FOUND", message: "Session not found" });
      }
      return reply.code(200).send(finished);
    },
  );
}
