import { randomBytes } from "node:crypto";
import type { TranscriptionTokenResponse } from "@copilot/contracts";
import type {
  IssueTranscriptionTokenInput,
  TranscriptionTokenProvider,
} from "../provider.interface.ts";

export interface FakeTranscriptionProviderOptions {
  endpoint?: string;
  model?: string;
  ttlSeconds?: number;
  now?: () => number;
}

export class FakeTranscriptionProvider implements TranscriptionTokenProvider {
  readonly name = "fake";
  private readonly endpoint: string;
  private readonly model: string;
  private readonly ttlSeconds: number;
  private readonly now: () => number;

  constructor(options: FakeTranscriptionProviderOptions = {}) {
    this.endpoint = options.endpoint ?? "wss://fake.asr.local/v1/realtime";
    this.model = options.model ?? "gpt-4o-transcribe";
    this.ttlSeconds = options.ttlSeconds ?? 600;
    this.now = options.now ?? (() => Date.now());
  }

  async issueToken(input: IssueTranscriptionTokenInput): Promise<TranscriptionTokenResponse> {
    const nonce = randomBytes(8).toString("hex");
    return {
      provider: this.name,
      token: `ek_fake_${input.channel}_${nonce}`,
      expiresAt: this.now() + this.ttlSeconds * 1000,
      endpoint: this.endpoint,
      model: this.model,
      sampleRate: 24_000,
    };
  }
}
