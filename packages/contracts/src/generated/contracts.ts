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
 * Language mode for transcription: automatic ES/EN detection or forced language.
 *
 * This interface was referenced by `Contracts`'s JSON-Schema
 * via the `definition` "TranscriptionLanguageMode".
 */
export type TranscriptionLanguageMode = "auto" | "es" | "en";
/**
 * Routing profile for LLM selection (suggestion-engine.md).
 *
 * This interface was referenced by `Contracts`'s JSON-Schema
 * via the `definition` "ModelProfile".
 */
export type ModelProfile = "ultra_fast" | "balanced" | "advanced" | "custom";
/**
 * This interface was referenced by `Contracts`'s JSON-Schema
 * via the `definition` "LlmProviderId".
 */
export type LlmProviderId = "openai" | "anthropic" | "gemini" | "fake";
/**
 * This interface was referenced by `Contracts`'s JSON-Schema
 * via the `definition` "SessionStatus".
 */
export type SessionStatus = "active" | "finished";
/**
 * This interface was referenced by `Contracts`'s JSON-Schema
 * via the `definition` "SuggestionStyle".
 */
export type SuggestionStyle = "technical" | "executive" | "brief" | "explanatory";
/**
 * This interface was referenced by `Contracts`'s JSON-Schema
 * via the `definition` "SuggestionDepth".
 */
export type SuggestionDepth = "short" | "medium" | "deep";
/**
 * This interface was referenced by `Contracts`'s JSON-Schema
 * via the `definition` "SuggestionStatus".
 */
export type SuggestionStatus = "streaming" | "completed" | "cancelled";
/**
 * Realtime WebSocket event (docs/02-api/realtime-events.md).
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
      type: "question.detected";
      payload: Question;
    }
  | {
      type: "suggestion.started";
      payload: Suggestion;
    }
  | {
      type: "suggestion.delta";
      payload: SuggestionDelta;
    }
  | {
      type: "suggestion.completed";
      payload: Suggestion;
    }
  | {
      type: "suggestion.cancelled";
      payload: SuggestionCancelled;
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
/**
 * This interface was referenced by `Contracts`'s JSON-Schema
 * via the `definition` "TranscriptionTokenRequest".
 */
export interface TranscriptionTokenRequest {
  sessionId: string;
  channel: TranscriptSource;
  language?: TranscriptionLanguageMode;
  /**
   * Optional technical vocabulary hints for the ASR provider.
   */
  prompt?: string;
}
/**
 * This interface was referenced by `Contracts`'s JSON-Schema
 * via the `definition` "TranscriptionTokenResponse".
 */
export interface TranscriptionTokenResponse {
  provider: string;
  token: string;
  /**
   * Unix epoch in milliseconds.
   */
  expiresAt: number;
  endpoint: string;
  model: string;
  sampleRate: number;
}
/**
 * This interface was referenced by `Contracts`'s JSON-Schema
 * via the `definition` "ModelInfo".
 */
export interface ModelInfo {
  id: string;
  provider: LlmProviderId;
  model: string;
  profile: ModelProfile;
  available: boolean;
}
/**
 * This interface was referenced by `Contracts`'s JSON-Schema
 * via the `definition` "ModelsResponse".
 */
export interface ModelsResponse {
  models: ModelInfo[];
}
/**
 * This interface was referenced by `Contracts`'s JSON-Schema
 * via the `definition` "SessionInfo".
 */
export interface SessionInfo {
  id: string;
  status: SessionStatus;
  startedAt: number;
  endedAt?: number;
  segmentCount: number;
}
/**
 * This interface was referenced by `Contracts`'s JSON-Schema
 * via the `definition` "PhaseLatencySummary".
 */
export interface PhaseLatencySummary {
  count: number;
  p50Ms: number;
  p95Ms: number;
  maxMs: number;
}
/**
 * This interface was referenced by `Contracts`'s JSON-Schema
 * via the `definition` "LatencyMetrics".
 */
export interface LatencyMetrics {
  transcriptionToken?: PhaseLatencySummary;
  wsIngest?: PhaseLatencySummary;
  questionDetection?: PhaseLatencySummary;
  llmTtft?: PhaseLatencySummary;
  llmTotal?: PhaseLatencySummary;
}
/**
 * This interface was referenced by `Contracts`'s JSON-Schema
 * via the `definition` "UsageSummary".
 */
export interface UsageSummary {
  subject: string;
  transcriptionTokensIssued: number;
  llmRequests: number;
  inputTokens: number;
  outputTokens: number;
  estimatedCostUsd: number;
  latency: LatencyMetrics;
}
/**
 * This interface was referenced by `Contracts`'s JSON-Schema
 * via the `definition` "Question".
 */
export interface Question {
  id: string;
  sessionId: string;
  text: string;
  source: TranscriptSource;
  timestamp: number;
  language?: string;
}
/**
 * This interface was referenced by `Contracts`'s JSON-Schema
 * via the `definition` "SuggestionAlternative".
 */
export interface SuggestionAlternative {
  rank: number;
  label: string;
  text: string;
}
/**
 * This interface was referenced by `Contracts`'s JSON-Schema
 * via the `definition` "Suggestion".
 */
export interface Suggestion {
  id: string;
  sessionId: string;
  questionId: string;
  style: SuggestionStyle;
  depth: SuggestionDepth;
  modelId: string;
  status: SuggestionStatus;
  alternatives: SuggestionAlternative[];
  timestamp: number;
}
/**
 * This interface was referenced by `Contracts`'s JSON-Schema
 * via the `definition` "SuggestionDelta".
 */
export interface SuggestionDelta {
  id: string;
  sessionId: string;
  questionId: string;
  delta: string;
  text: string;
  alternatives: SuggestionAlternative[];
}
/**
 * This interface was referenced by `Contracts`'s JSON-Schema
 * via the `definition` "SuggestionCancelled".
 */
export interface SuggestionCancelled {
  id: string;
  sessionId: string;
  questionId: string;
}
