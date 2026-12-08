/* eslint-disable */
// GENERATED from schemas/contracts.schema.json. Do not edit: run `pnpm contracts:generate`.

/**
 * Audio channel a segment comes from: remote participants (system loopback) or the user (microphone).
 *
 * This interface was referenced by `Contracts`'s JSON-Schema
 * via the `definition` "TranscriptSource".
 */
export type TranscriptSource = "system" | "microphone";
/**
 * Partial segments are updated in place (same id) until they become final.
 *
 * This interface was referenced by `Contracts`'s JSON-Schema
 * via the `definition` "TranscriptStatus".
 */
export type TranscriptStatus = "partial" | "final";
/**
 * Realtime WebSocket event. M0 covers transcript and error events; question/suggestion events are added in M4 (docs/02-api/realtime-events.md).
 *
 * This interface was referenced by `Contracts`'s JSON-Schema
 * via the `definition` "CopilotEvent".
 */
export type CopilotEvent =
  | {
      type: "transcript.delta";
      payload: TranscriptSegment;
    }
  | {
      type: "transcript.final";
      payload: TranscriptSegment;
    }
  | {
      type: "error";
      payload: ErrorInfo;
    };

/**
 * This interface was referenced by `Contracts`'s JSON-Schema
 * via the `definition` "TranscriptSegment".
 */
export interface TranscriptSegment {
  id: string;
  sessionId: string;
  source: TranscriptSource;
  text: string;
  /**
   * Unix epoch in milliseconds.
   */
  timestamp: number;
  status: TranscriptStatus;
  /**
   * BCP 47 language tag, e.g. "es" or "en".
   */
  language?: string;
}
/**
 * This interface was referenced by `Contracts`'s JSON-Schema
 * via the `definition` "ErrorInfo".
 */
export interface ErrorInfo {
  code: string;
  message: string;
  retryable?: boolean;
}
