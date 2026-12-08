import type { UsageSummary } from "@copilot/contracts";
import type { LatencyTracker } from "../../infrastructure/logging/latency-metrics.ts";

interface ModelPricePer1k {
  inputUsd: number;
  outputUsd: number;
}

const DEFAULT_PRICING: Record<string, ModelPricePer1k> = {
  "gpt-4o-mini": { inputUsd: 0.00015, outputUsd: 0.0006 },
  "gpt-4o": { inputUsd: 0.0025, outputUsd: 0.01 },
  "o3-mini": { inputUsd: 0.0011, outputUsd: 0.0044 },
  "claude-haiku-4-5": { inputUsd: 0.0008, outputUsd: 0.004 },
  "claude-sonnet-4-5": { inputUsd: 0.003, outputUsd: 0.015 },
};

interface SubjectUsage {
  transcriptionTokensIssued: number;
  llmRequests: number;
  inputTokens: number;
  outputTokens: number;
  estimatedCostUsd: number;
}

export class UsageService {
  private readonly bySubject = new Map<string, SubjectUsage>();
  private readonly latency: LatencyTracker;

  constructor(latency: LatencyTracker) {
    this.latency = latency;
  }

  private ensure(subject: string): SubjectUsage {
    let entry = this.bySubject.get(subject);
    if (!entry) {
      entry = {
        transcriptionTokensIssued: 0,
        llmRequests: 0,
        inputTokens: 0,
        outputTokens: 0,
        estimatedCostUsd: 0,
      };
      this.bySubject.set(subject, entry);
    }
    return entry;
  }

  recordTranscriptionToken(subject: string): void {
    this.ensure(subject).transcriptionTokensIssued += 1;
  }

  recordLlmUsage(subject: string, model: string, inputTokens: number, outputTokens: number): void {
    const entry = this.ensure(subject);
    entry.llmRequests += 1;
    entry.inputTokens += Math.max(0, inputTokens);
    entry.outputTokens += Math.max(0, outputTokens);

    const price = DEFAULT_PRICING[model];
    if (price) {
      entry.estimatedCostUsd +=
        (inputTokens / 1000) * price.inputUsd + (outputTokens / 1000) * price.outputUsd;
    }
  }

  getSummary(subject: string): UsageSummary {
    const entry = this.ensure(subject);
    return {
      subject,
      transcriptionTokensIssued: entry.transcriptionTokensIssued,
      llmRequests: entry.llmRequests,
      inputTokens: entry.inputTokens,
      outputTokens: entry.outputTokens,
      estimatedCostUsd: Number(entry.estimatedCostUsd.toFixed(6)),
      latency: this.latency.summary(),
    };
  }
}
