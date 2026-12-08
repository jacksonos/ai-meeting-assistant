import type {
  ModelProfile,
  SuggestionDepth,
  SuggestionStyle,
  TranscriptionLanguageMode,
} from "@copilot/contracts";
import type { FastifyInstance } from "fastify";
import type { AuthService } from "../authentication/auth-service.ts";
import { getAuthClaims, requireAuth } from "../authentication/routes.ts";
import type { SuggestionService } from "./service.ts";

interface RequestSuggestionBody {
  sessionId?: unknown;
  question?: unknown;
  style?: unknown;
  depth?: unknown;
  language?: unknown;
  modelProfile?: unknown;
}

interface PreferencesBody {
  style?: unknown;
  depth?: unknown;
  language?: unknown;
  modelProfile?: unknown;
}

const STYLES = new Set<SuggestionStyle>(["technical", "executive", "brief", "explanatory"]);
const DEPTHS = new Set<SuggestionDepth>(["short", "medium", "deep"]);
const LANGUAGES = new Set<TranscriptionLanguageMode>(["auto", "es", "en"]);
const PROFILES = new Set<ModelProfile>(["ultra_fast", "balanced", "advanced", "custom"]);

export function registerSuggestionRoutes(
  app: FastifyInstance,
  authService: AuthService,
  suggestions: SuggestionService,
): void {
  const auth = requireAuth(authService);

  app.post("/v1/suggestions", { preHandler: auth }, async (request, reply) => {
    const subject = getAuthClaims(request)?.sub ?? "unknown";
    const body = (request.body ?? {}) as RequestSuggestionBody;
    if (typeof body.sessionId !== "string" || body.sessionId.trim().length === 0) {
      return reply
        .code(400)
        .send({ code: "INVALID_REQUEST", message: "sessionId must be a non-empty string" });
    }
    const style =
      typeof body.style === "string" && STYLES.has(body.style as SuggestionStyle)
        ? (body.style as SuggestionStyle)
        : undefined;
    const depth =
      typeof body.depth === "string" && DEPTHS.has(body.depth as SuggestionDepth)
        ? (body.depth as SuggestionDepth)
        : undefined;
    const language =
      typeof body.language === "string" && LANGUAGES.has(body.language as TranscriptionLanguageMode)
        ? (body.language as TranscriptionLanguageMode)
        : undefined;
    const modelProfile =
      typeof body.modelProfile === "string" && PROFILES.has(body.modelProfile as ModelProfile)
        ? (body.modelProfile as ModelProfile)
        : undefined;

    const result = await suggestions.requestSuggestion(subject, {
      sessionId: body.sessionId.trim(),
      question: typeof body.question === "string" ? body.question : undefined,
      style,
      depth,
      language,
      modelProfile,
    });
    return reply.code(200).send(result);
  });

  app.post<{ Params: { sessionId: string } }>(
    "/v1/suggestions/:sessionId/cancel",
    { preHandler: auth },
    async (request, reply) => {
      const subject = getAuthClaims(request)?.sub ?? "unknown";
      const cancelled = await suggestions.cancelActive(subject, request.params.sessionId);
      return reply.code(200).send({ cancelled });
    },
  );

  app.put("/v1/suggestions/preferences", { preHandler: auth }, async (request, reply) => {
    const subject = getAuthClaims(request)?.sub ?? "unknown";
    const body = (request.body ?? {}) as PreferencesBody;
    const updated = suggestions.setPreferences(subject, {
      ...(typeof body.style === "string" && STYLES.has(body.style as SuggestionStyle)
        ? { style: body.style as SuggestionStyle }
        : {}),
      ...(typeof body.depth === "string" && DEPTHS.has(body.depth as SuggestionDepth)
        ? { depth: body.depth as SuggestionDepth }
        : {}),
      ...(typeof body.language === "string" &&
      LANGUAGES.has(body.language as TranscriptionLanguageMode)
        ? { language: body.language as TranscriptionLanguageMode }
        : {}),
      ...(typeof body.modelProfile === "string" && PROFILES.has(body.modelProfile as ModelProfile)
        ? { modelProfile: body.modelProfile as ModelProfile }
        : {}),
    });
    return reply.code(200).send(updated);
  });
}
