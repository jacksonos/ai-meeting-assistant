import type { TranscriptionTokenResponse } from "@copilot/contracts";
import {
  TranscriptionProviderError,
  type IssueTranscriptionTokenInput,
  type TranscriptionTokenProvider,
} from "../provider.interface.ts";

export interface OpenAiTranscriptionProviderOptions {
  apiKey?: string | undefined;
  baseUrl: string;
  realtimeUrl: string;
  model: string;
  ttlSeconds: number;
  fetchImpl?: typeof fetch;
}

interface OpenAiClientSecretResponse {
  value?: unknown;
  expires_at?: unknown;
}

const SAMPLE_RATE_HZ = 24_000;

export class OpenAiTranscriptionProvider implements TranscriptionTokenProvider {
  readonly name = "openai";
  private readonly apiKey: string | undefined;
  private readonly baseUrl: string;
  private readonly realtimeUrl: string;
  private readonly model: string;
  private readonly ttlSeconds: number;
  private readonly fetchImpl: typeof fetch;

  constructor(options: OpenAiTranscriptionProviderOptions) {
    this.apiKey = options.apiKey;
    this.baseUrl = options.baseUrl.replace(/\/+$/, "");
    this.realtimeUrl = options.realtimeUrl;
    this.model = options.model;
    this.ttlSeconds = options.ttlSeconds;
    this.fetchImpl = options.fetchImpl ?? fetch;
  }

  async issueToken(input: IssueTranscriptionTokenInput): Promise<TranscriptionTokenResponse> {
    if (!this.apiKey) {
      throw new TranscriptionProviderError(
        "PROVIDER_NOT_CONFIGURED",
        "OpenAI API key is not configured on the gateway",
        503,
        false,
      );
    }

    const transcription: Record<string, string> = {
      model: this.model,
    };
    if (input.language !== "auto") {
      transcription.language = input.language;
    }
    if (input.prompt && input.prompt.length > 0) {
      transcription.prompt = input.prompt;
    }

    const payload = {
      expires_after: {
        anchor: "created_at",
        seconds: this.ttlSeconds,
      },
      session: {
        type: "transcription",
        audio: {
          input: {
            format: {
              type: "audio/pcm",
              rate: SAMPLE_RATE_HZ,
            },
            transcription,
            turn_detection: {
              type: "server_vad",
              threshold: 0.5,
              prefix_padding_ms: 300,
              silence_duration_ms: 500,
            },
          },
        },
      },
    };

    let response: Response;
    try {
      response = await this.fetchImpl(`${this.baseUrl}/v1/realtime/client_secrets`, {
        method: "POST",
        headers: {
          Authorization: `Bearer ${this.apiKey}`,
          "Content-Type": "application/json",
        },
        body: JSON.stringify(payload),
      });
    } catch {
      throw new TranscriptionProviderError(
        "UPSTREAM_ERROR",
        "Failed to reach OpenAI Realtime client_secrets endpoint",
        502,
        true,
      );
    }

    if (!response.ok) {
      throw new TranscriptionProviderError(
        "UPSTREAM_ERROR",
        `OpenAI Realtime client_secrets returned HTTP ${response.status}`,
        502,
        response.status >= 500 || response.status === 429,
      );
    }

    let data: OpenAiClientSecretResponse;
    try {
      data = (await response.json()) as OpenAiClientSecretResponse;
    } catch {
      throw new TranscriptionProviderError(
        "UPSTREAM_ERROR",
        "Invalid JSON received from OpenAI Realtime client_secrets",
        502,
        true,
      );
    }

    if (
      typeof data.value !== "string" ||
      data.value.length === 0 ||
      typeof data.expires_at !== "number" ||
      !Number.isFinite(data.expires_at)
    ) {
      throw new TranscriptionProviderError(
        "UPSTREAM_ERROR",
        "Malformed response from OpenAI Realtime client_secrets",
        502,
        true,
      );
    }

    return {
      provider: this.name,
      token: data.value,
      expiresAt: Math.round(data.expires_at * 1000),
      endpoint: this.realtimeUrl,
      model: this.model,
      sampleRate: SAMPLE_RATE_HZ,
    };
  }
}
