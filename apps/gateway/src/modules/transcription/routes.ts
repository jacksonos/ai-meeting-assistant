import type { FastifyInstance } from "fastify";
import { TranscriptionProviderError } from "../../providers/transcription/provider.interface.ts";
import type { AuthService } from "../authentication/auth-service.ts";
import { getAuthClaims, requireAuth } from "../authentication/routes.ts";
import {
  TranscriptionRequestError,
  type RawTranscriptionTokenBody,
  type TranscriptionTokenService,
} from "./service.ts";

export function registerTranscriptionRoutes(
  app: FastifyInstance,
  authService: AuthService,
  transcriptionService: TranscriptionTokenService,
): void {
  app.post(
    "/v1/transcription/token",
    { preHandler: requireAuth(authService) },
    async (request, reply) => {
      const subject = getAuthClaims(request)?.sub ?? "unknown";
      const body = (request.body ?? {}) as RawTranscriptionTokenBody;

      try {
        const result = await transcriptionService.issueToken(subject, body);
        return reply.code(200).send(result);
      } catch (err) {
        if (err instanceof TranscriptionRequestError) {
          return reply
            .code(err.statusCode)
            .send({ code: err.code, message: err.message, retryable: err.retryable });
        }
        if (err instanceof TranscriptionProviderError) {
          return reply
            .code(err.statusCode)
            .send({ code: err.code, message: err.message, retryable: err.retryable });
        }
        throw err;
      }
    },
  );
}
