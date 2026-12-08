import type {
  TranscriptSource,
  TranscriptionLanguageMode,
  TranscriptionTokenResponse,
} from "@copilot/contracts";

export interface IssueTranscriptionTokenInput {
  sessionId: string;
  channel: TranscriptSource;
  language: TranscriptionLanguageMode;
  prompt?: string | undefined;
  subject: string;
}

export interface TranscriptionTokenProvider {
  readonly name: string;
  issueToken(input: IssueTranscriptionTokenInput): Promise<TranscriptionTokenResponse>;
}

export type TranscriptionProviderErrorCode = "PROVIDER_NOT_CONFIGURED" | "UPSTREAM_ERROR";

export class TranscriptionProviderError extends Error {
  readonly code: TranscriptionProviderErrorCode;
  readonly statusCode: number;
  readonly retryable: boolean;

  constructor(
    code: TranscriptionProviderErrorCode,
    message: string,
    statusCode: number,
    retryable: boolean,
  ) {
    super(message);
    this.name = "TranscriptionProviderError";
    this.code = code;
    this.statusCode = statusCode;
    this.retryable = retryable;
  }
}
