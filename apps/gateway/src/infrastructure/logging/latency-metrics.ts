import type { LatencyMetrics, PhaseLatencySummary } from "@copilot/contracts";

export type LatencyPhase =
  | "transcriptionToken"
  | "wsIngest"
  | "questionDetection"
  | "llmTtft"
  | "llmTotal";

const DEFAULT_WINDOW_SIZE = 500;

function percentile(sorted: number[], p: number): number {
  if (sorted.length === 0) return 0;
  const idx = Math.min(sorted.length - 1, Math.max(0, Math.ceil(sorted.length * p) - 1));
  return sorted[idx] ?? 0;
}

/** Bounded sliding-window latency tracker per processing phase. */
export class LatencyTracker {
  private readonly maxSamples: number;
  private readonly samples = new Map<LatencyPhase, number[]>();

  constructor(maxSamples: number = DEFAULT_WINDOW_SIZE) {
    this.maxSamples = maxSamples;
  }

  record(phase: LatencyPhase, durationMs: number): void {
    if (!Number.isFinite(durationMs) || durationMs < 0) return;
    const list = this.samples.get(phase) ?? [];
    list.push(durationMs);
    if (list.length > this.maxSamples) {
      list.shift();
    }
    this.samples.set(phase, list);
  }

  phaseSummary(phase: LatencyPhase): PhaseLatencySummary | undefined {
    const list = this.samples.get(phase);
    if (!list || list.length === 0) return undefined;
    const sorted = [...list].sort((a, b) => a - b);
    const maxMs = sorted[sorted.length - 1] ?? 0;
    return {
      count: sorted.length,
      p50Ms: Number(percentile(sorted, 0.5).toFixed(2)),
      p95Ms: Number(percentile(sorted, 0.95).toFixed(2)),
      maxMs: Number(maxMs.toFixed(2)),
    };
  }

  summary(): LatencyMetrics {
    const out: LatencyMetrics = {};
    const tToken = this.phaseSummary("transcriptionToken");
    if (tToken) out.transcriptionToken = tToken;
    const ws = this.phaseSummary("wsIngest");
    if (ws) out.wsIngest = ws;
    const qd = this.phaseSummary("questionDetection");
    if (qd) out.questionDetection = qd;
    const ttft = this.phaseSummary("llmTtft");
    if (ttft) out.llmTtft = ttft;
    const total = this.phaseSummary("llmTotal");
    if (total) out.llmTotal = total;
    return out;
  }
}
