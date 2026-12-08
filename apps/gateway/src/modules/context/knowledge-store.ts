import type { FastifyInstance } from "fastify";
import type { AuthService } from "../authentication/auth-service.ts";
import { getAuthClaims, requireAuth } from "../authentication/routes.ts";

export interface UserKnowledgeItem {
  id: string;
  category: string;
  content: string;
  updatedAt: number;
}

/**
 * Editable/deletable User Knowledge memory (context-engine.md).
 * Kept strictly separate from transient meeting transcripts.
 */
export class UserKnowledgeStore {
  private readonly bySubject = new Map<string, Map<string, UserKnowledgeItem>>();
  private readonly now: () => number;

  constructor(now: () => number = () => Date.now()) {
    this.now = now;
  }

  list(subject: string): UserKnowledgeItem[] {
    const map = this.bySubject.get(subject);
    return map ? [...map.values()] : [];
  }

  upsert(subject: string, id: string, category: string, content: string): UserKnowledgeItem {
    let map = this.bySubject.get(subject);
    if (!map) {
      map = new Map();
      this.bySubject.set(subject, map);
    }
    const item: UserKnowledgeItem = {
      id: id.trim(),
      category: category.trim() || "general",
      content: content.trim(),
      updatedAt: this.now(),
    };
    map.set(item.id, item);
    return item;
  }

  remove(subject: string, id: string): boolean {
    return this.bySubject.get(subject)?.delete(id) ?? false;
  }
}

interface UpsertKnowledgeBody {
  category?: unknown;
  content?: unknown;
}

export function registerKnowledgeRoutes(
  app: FastifyInstance,
  authService: AuthService,
  knowledge: UserKnowledgeStore,
): void {
  const auth = requireAuth(authService);

  app.get("/v1/knowledge", { preHandler: auth }, async (request, reply) => {
    const subject = getAuthClaims(request)?.sub ?? "unknown";
    return reply.code(200).send({ items: knowledge.list(subject) });
  });

  app.put<{ Params: { id: string } }>(
    "/v1/knowledge/:id",
    { preHandler: auth },
    async (request, reply) => {
      const subject = getAuthClaims(request)?.sub ?? "unknown";
      const body = (request.body ?? {}) as UpsertKnowledgeBody;
      if (typeof body.content !== "string" || body.content.trim().length === 0) {
        return reply
          .code(400)
          .send({ code: "INVALID_REQUEST", message: "content must be a non-empty string" });
      }
      const category = typeof body.category === "string" ? body.category : "general";
      const item = knowledge.upsert(subject, request.params.id, category, body.content);
      return reply.code(200).send(item);
    },
  );

  app.delete<{ Params: { id: string } }>(
    "/v1/knowledge/:id",
    { preHandler: auth },
    async (request, reply) => {
      const subject = getAuthClaims(request)?.sub ?? "unknown";
      const removed = knowledge.remove(subject, request.params.id);
      if (!removed) {
        return reply.code(404).send({ code: "NOT_FOUND", message: "Knowledge item not found" });
      }
      return reply.code(200).send({ deleted: true });
    },
  );
}
