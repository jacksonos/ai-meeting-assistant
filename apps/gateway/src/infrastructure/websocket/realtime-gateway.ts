import type { CopilotEvent, TranscriptSegment } from "@copilot/contracts";
import websocket from "@fastify/websocket";
import type { FastifyInstance } from "fastify";
import type { AuthService } from "../../modules/authentication/auth-service.ts";
import type { SessionStore } from "../../modules/sessions/store.ts";
import type { LatencyTracker } from "../logging/latency-metrics.ts";

export type TranscriptListener = (
  subject: string,
  event: Extract<CopilotEvent, { type: "transcript.delta" | "transcript.final" }>,
) => void;

function isValidTranscriptSegment(
  raw: unknown,
  expectedStatus: "partial" | "final",
): raw is TranscriptSegment {
  if (!raw || typeof raw !== "object") return false;
  const seg = raw as Partial<TranscriptSegment>;
  return (
    typeof seg.id === "string" &&
    seg.id.length > 0 &&
    typeof seg.sessionId === "string" &&
    seg.sessionId.length > 0 &&
    (seg.source === "system" || seg.source === "microphone") &&
    typeof seg.text === "string" &&
    typeof seg.timestamp === "number" &&
    Number.isInteger(seg.timestamp) &&
    seg.timestamp >= 0 &&
    seg.status === expectedStatus &&
    (seg.language === undefined || typeof seg.language === "string")
  );
}

function parseTranscriptEvent(
  rawText: string,
): Extract<CopilotEvent, { type: "transcript.delta" | "transcript.final" }> | null {
  let parsed: unknown;
  try {
    parsed = JSON.parse(rawText);
  } catch {
    return null;
  }
  if (!parsed || typeof parsed !== "object") return null;
  const ev = parsed as { type?: unknown; payload?: unknown };
  if (ev.type === "transcript.delta" && isValidTranscriptSegment(ev.payload, "partial")) {
    return { type: "transcript.delta", payload: ev.payload };
  }
  if (ev.type === "transcript.final" && isValidTranscriptSegment(ev.payload, "final")) {
    return { type: "transcript.final", payload: ev.payload };
  }
  return null;
}

export function registerRealtimeGateway(
  app: FastifyInstance,
  options: {
    authService: AuthService;
    sessions: SessionStore;
    latency: LatencyTracker;
    onTranscript?: TranscriptListener;
  },
): void {
  void app.register(websocket);

  void app.register(async (scoped) => {
    scoped.get("/v1/realtime", { websocket: true }, (socket, request) => {
      const query = request.query as { token?: unknown } | undefined;
      const authHeader =
        typeof request.headers.authorization === "string"
          ? request.headers.authorization
          : typeof query?.token === "string"
            ? `Bearer ${query.token}`
            : undefined;

      let subject: string;
      try {
        subject = options.authService.verifyAuthorizationHeader(authHeader).sub;
      } catch {
        socket.close(1008, "Unauthorized");
        return;
      }

      socket.on("message", (rawData: Buffer | ArrayBuffer | Buffer[]) => {
        const startedAt = performance.now();
        const text = Buffer.isBuffer(rawData)
          ? rawData.toString("utf8")
          : Array.isArray(rawData)
            ? Buffer.concat(rawData).toString("utf8")
            : Buffer.from(rawData).toString("utf8");

        const event = parseTranscriptEvent(text);
        if (!event) {
          const errEvent: CopilotEvent = {
            type: "error",
            payload: {
              code: "INVALID_EVENT",
              message: "Expected transcript.delta or transcript.final CopilotEvent",
              retryable: false,
            },
          };
          socket.send(JSON.stringify(errEvent));
          return;
        }

        options.sessions.upsertTranscript(subject, event.payload);
        options.latency.record("wsIngest", performance.now() - startedAt);
        options.onTranscript?.(subject, event);
      });
    });
  });
}
