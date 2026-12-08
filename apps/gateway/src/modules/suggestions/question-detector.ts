import { randomUUID } from "node:crypto";
import type { Question, TranscriptSegment } from "@copilot/contracts";
import type { LatencyTracker } from "../../infrastructure/logging/latency-metrics.ts";

const DEFAULT_COOLDOWN_MS = 8000;

const QUESTION_STARTERS_EN =
  /^(what|how|why|when|where|who|which|could|would|can|do|does|did|is|are|will|should)\b/i;
const QUESTION_STARTERS_ES =
  /^(qué|que|cómo|como|por qué|cuándo|cuando|dónde|donde|quién|quien|cuál|cual|puedes|podrías|podemos|tienes|sabes|crees|cuánto|cuanto)\b/i;

function normalizeQuestion(text: string): string {
  return text
    .toLowerCase()
    .replace(/[¿?.,!;:'"()]/g, " ")
    .replace(/\s+/g, " ")
    .trim();
}

export function looksLikeQuestion(text: string): boolean {
  const trimmed = text.trim();
  if (trimmed.length < 6) return false;
  if (trimmed.includes("?") || trimmed.includes("¿")) return true;
  if (QUESTION_STARTERS_EN.test(trimmed) || QUESTION_STARTERS_ES.test(trimmed)) {
    return trimmed.split(/\s+/).length >= 3;
  }
  return false;
}

/**
 * Fast (< 1 ms) heuristic bilingual ES/EN question detector (ADR-019).
 * Only auto-triggers on remote (`system`) `final` segments and deduplicates
 * normalized questions within `cooldownMs`.
 */
export class QuestionDetector {
  private readonly cooldownMs: number;
  private readonly now: () => number;
  private readonly latency: LatencyTracker | undefined;
  private readonly recentBySession = new Map<string, Map<string, number>>();

  constructor(
    options: {
      cooldownMs?: number;
      now?: () => number;
      latency?: LatencyTracker;
    } = {},
  ) {
    this.cooldownMs = options.cooldownMs ?? DEFAULT_COOLDOWN_MS;
    this.now = options.now ?? (() => Date.now());
    this.latency = options.latency;
  }

  detect(segment: TranscriptSegment): Question | null {
    if (segment.source !== "system" || segment.status !== "final") {
      return null;
    }

    const startedAt = performance.now();
    const isQ = looksLikeQuestion(segment.text);
    this.latency?.record("questionDetection", performance.now() - startedAt);
    if (!isQ) return null;

    const norm = normalizeQuestion(segment.text);
    if (norm.length === 0) return null;

    const ts = this.now();
    let seen = this.recentBySession.get(segment.sessionId);
    if (!seen) {
      seen = new Map();
      this.recentBySession.set(segment.sessionId, seen);
    }

    const prev = seen.get(norm);
    if (prev !== undefined && ts - prev < this.cooldownMs) {
      return null;
    }
    seen.set(norm, ts);

    // Prune expired entries
    for (const [k, v] of seen) {
      if (ts - v >= this.cooldownMs) {
        seen.delete(k);
      }
    }

    return {
      id: `q-${randomUUID()}`,
      sessionId: segment.sessionId,
      text: segment.text.trim(),
      source: segment.source,
      timestamp: segment.timestamp,
      ...(segment.language !== undefined ? { language: segment.language } : {}),
    };
  }
}
