import type { TranscriptionTokenResponse } from "@copilot/contracts";
import {
  TranscriptionProviderError,
  type TranscriptionTokenProvider,
} from "../provider.interface.ts";

export interface GeminiTranscriptionProviderOptions {
  apiKey?: string | undefined;
  baseUrl: string;
  apiVersion?: string | undefined;
  realtimeUrl: string;
  model: string;
  ttlSeconds: number;
  fetchImpl?: typeof fetch;
  now?: () => number;
}

interface GeminiAuthTokenResponse {
  name?: unknown;
  expireTime?: unknown;
}

const SAMPLE_RATE_HZ = 24_000;

export class GeminiTranscriptionProvider implements TranscriptionTokenProvider {
  readonly name = "gemini";
  private readonly apiKey: string | undefined;
  private readonly baseUrl: string;
  private readonly apiVersion: string;
  private readonly realtimeUrl: string;
  private readonly model: string;
  private readonly ttlSeconds: number;
  private readonly fetchImpl: typeof fetch;
  private readonly now: () => number;

  constructor(options: GeminiTranscriptionProviderOptions) {
    this.apiKey = options.apiKey;
    this.baseUrl = options.baseUrl.replace(/\/+$/, "");
    this.apiVersion = (options.apiVersion || "v1beta").replace(/^\/+|\/+$/g, "");
    this.realtimeUrl = options.realtimeUrl;
    this.model = options.model;
    this.ttlSeconds = options.ttlSeconds;
    this.fetchImpl = options.fetchImpl ?? fetch;
    this.now = options.now ?? (() => Date.now());
  }

  async issueToken(): Promise<TranscriptionTokenResponse> {
    if (!this.apiKey) {
      throw new TranscriptionProviderError(
        "PROVIDER_NOT_CONFIGURED",
        "Gemini API key is not configured on the gateway",
        503,
        false,
      );
    }

    const nowMs = this.now();
    const expireTime = new Date(nowMs + this.ttlSeconds * 1000).toISOString();
    const newSessionExpireTime = new Date(
      nowMs + Math.min(this.ttlSeconds, 60) * 1000,
    ).toISOString();

    let response: Response;
    try {
      response = await this.fetchImpl(`${this.baseUrl}/${this.apiVersion}/auth_tokens`, {
        method: "POST",
        headers: {
          "x-goog-api-key": this.apiKey,
          "Content-Type": "application/json",
        },
        body: JSON.stringify({
          uses: 1,
          expireTime,
          newSessionExpireTime,
        }),
      });
    } catch {
      throw new TranscriptionProviderError(
        "UPSTREAM_ERROR",
        "Failed to reach Gemini Live auth_tokens endpoint",
        502,
        true,
      );
    }

    if (!response.ok) {
      throw new TranscriptionProviderError(
        "UPSTREAM_ERROR",
        `Gemini Live auth_tokens returned HTTP ${response.status}`,
        502,
        response.status >= 500 || response.status === 429,
      );
    }

    let data: GeminiAuthTokenResponse;
    try {
      data = (await response.json()) as GeminiAuthTokenResponse;
    } catch {
      throw new TranscriptionProviderError(
        "UPSTREAM_ERROR",
        "Invalid JSON received from Gemini Live auth_tokens",
        502,
        true,
      );
    }

    if (typeof data.name !== "string" || data.name.length === 0) {
      throw new TranscriptionProviderError(
        "UPSTREAM_ERROR",
        "Malformed response from Gemini Live auth_tokens",
        502,
        true,
      );
    }

    const parsedExpiresAt =
      typeof data.expireTime === "string" ? Date.parse(data.expireTime) : Number.NaN;
    const expiresAt = Number.isFinite(parsedExpiresAt)
      ? Math.round(parsedExpiresAt)
      : Math.round(nowMs + this.ttlSeconds * 1000);

    return {
      provider: this.name,
      token: data.name,
      expiresAt,
      endpoint: this.realtimeUrl,
      model: this.model,
      sampleRate: SAMPLE_RATE_HZ,
    };
  }
}
