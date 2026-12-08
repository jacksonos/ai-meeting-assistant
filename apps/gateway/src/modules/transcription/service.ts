import type {
  TranscriptSource,
  TranscriptionLanguageMode,
  TranscriptionTokenResponse,
} from "@copilot/contracts";
import type { LatencyTracker } from "../../infrastructure/logging/latency-metrics.ts";
import type { SlidingWindowRateLimiter } from "../../infrastructure/security/rate-limiter.ts";
import type { TranscriptionTokenProvider } from "../../providers/transcription/provider.interface.ts";
import type { UsageService } from "../usage/service.ts";

const MAX_PROMPT_LENGTH = 1000;

export class TranscriptionRequestError extends Error {
  readonly code: string;
  readonly statusCode: number;
  readonly retryable: boolean;

  constructor(code: string, message: string, statusCode: number, retryable: boolean) {
    super(message);
    this.name = "TranscriptionRequestError";
    this.code = code;
    this.statusCode = statusCode;
    this.retryable = retryable;
  }
}

export interface RawTranscriptionTokenBody {
  sessionId?: unknown;
  channel?: unknown;
  language?: unknown;
  prompt?: unknown;
}

function isTranscriptSource(value: unknown): value is TranscriptSource {
  return value === "system" || value === "microphone";
}

function isLanguageMode(value: unknown): value is TranscriptionLanguageMode {
  return value === "auto" || value === "es" || value === "en";
}

export class TranscriptionTokenService {
  private readonly provider: TranscriptionTokenProvider;
  private readonly rateLimiter: SlidingWindowRateLimiter;
  private readonly usage: UsageService | undefined;
  private readonly latency: LatencyTracker | undefined;
  private readonly issuedBySubject = new Map<string, number>();

  constructor(
    provider: TranscriptionTokenProvider,
    rateLimiter: SlidingWindowRateLimiter,
    usage?: UsageService,
    latency?: LatencyTracker,
  ) {
    this.provider = provider;
    this.rateLimiter = rateLimiter;
    this.usage = usage;
    this.latency = latency;
  }

  async issueToken(
    subject: string,
    rawBody: RawTranscriptionTokenBody,
  ): Promise<TranscriptionTokenResponse> {
    if (typeof rawBody.sessionId !== "string" || rawBody.sessionId.trim().length === 0) {
      throw new TranscriptionRequestError(
        "INVALID_REQUEST",
        "sessionId must be a non-empty string",
        400,
        false,
      );
    }
    if (!isTranscriptSource(rawBody.channel)) {
      throw new TranscriptionRequestError(
        "INVALID_REQUEST",
        "channel must be 'system' or 'microphone'",
        400,
        false,
      );
    }

    let language: TranscriptionLanguageMode = "auto";
    if (rawBody.language !== undefined) {
      if (!isLanguageMode(rawBody.language)) {
        throw new TranscriptionRequestError(
          "INVALID_REQUEST",
          "language must be 'auto', 'es', or 'en'",
          400,
          false,
        );
      }
      language = rawBody.language;
    }

    let prompt: string | undefined;
    if (rawBody.prompt !== undefined) {
      if (typeof rawBody.prompt !== "string") {
        throw new TranscriptionRequestError(
          "INVALID_REQUEST",
          "prompt must be a string",
          400,
          false,
        );
      }
      const trimmed = rawBody.prompt.trim();
      if (trimmed.length > MAX_PROMPT_LENGTH) {
        throw new TranscriptionRequestError(
          "INVALID_REQUEST",
          `prompt must be at most ${MAX_PROMPT_LENGTH} characters`,
          400,
          false,
        );
      }
      if (trimmed.length > 0) {
        prompt = trimmed;
      }
    }

    const limit = this.rateLimiter.consume(subject);
    if (!limit.allowed) {
      throw new TranscriptionRequestError(
        "RATE_LIMITED",
        "Too many transcription token requests",
        429,
        true,
      );
    }

    const startedAt = performance.now();
    const response = await this.provider.issueToken({
      sessionId: rawBody.sessionId.trim(),
      channel: rawBody.channel,
      language,
      prompt,
      subject,
    });
    this.latency?.record("transcriptionToken", performance.now() - startedAt);
    this.usage?.recordTranscriptionToken(subject);

    this.issuedBySubject.set(subject, (this.issuedBySubject.get(subject) ?? 0) + 1);
    return response;
  }

  getIssuedCount(subject: string): number {
    return this.issuedBySubject.get(subject) ?? 0;
  }
}
