import { randomBytes } from "node:crypto";
import type { LlmProviderId } from "@copilot/contracts";

export type TranscriptionProviderKind = "openai" | "fake";

export interface GatewayConfig {
  host: string;
  port: number;
  logLevel: string;
  authSecret: string;
  authApiKey: string | undefined;
  authTokenTtlSeconds: number;
  transcriptionProvider: TranscriptionProviderKind;
  openaiApiKey: string | undefined;
  openaiBaseUrl: string;
  openaiRealtimeUrl: string;
  openaiTranscriptionModel: string;
  transcriptionTokenTtlSeconds: number;
  tokenRateLimitPerMinute: number;
  anthropicApiKey: string | undefined;
  anthropicBaseUrl: string;
  llmDefaultProvider: LlmProviderId;
  modelUltraFast: string;
  modelBalanced: string;
  modelAdvanced: string;
  anthropicModelUltraFast: string;
  anthropicModelBalanced: string;
  anthropicModelAdvanced: string;
}

function parsePositiveInt(raw: string | undefined, fallback: number, name: string): number {
  if (raw === undefined || raw === "") return fallback;
  const value = Number(raw);
  if (!Number.isInteger(value) || value <= 0) {
    throw new Error(`Invalid ${name}: ${raw}`);
  }
  return value;
}

function parseProvider(raw: string | undefined): TranscriptionProviderKind {
  if (raw === undefined || raw === "" || raw === "openai") return "openai";
  if (raw === "fake") return "fake";
  throw new Error(`Invalid TRANSCRIPTION_PROVIDER: ${raw}`);
}

function parseLlmProvider(raw: string | undefined): LlmProviderId {
  if (raw === undefined || raw === "" || raw === "openai") return "openai";
  if (raw === "anthropic" || raw === "fake") return raw;
  throw new Error(`Invalid LLM_DEFAULT_PROVIDER: ${raw}`);
}

export function loadConfig(env: NodeJS.ProcessEnv = process.env): GatewayConfig {
  const port = Number(env.PORT ?? 8080);
  if (!Number.isInteger(port) || port < 0 || port > 65_535) {
    throw new Error(`Invalid PORT: ${env.PORT}`);
  }
  const authSecret =
    env.GATEWAY_AUTH_SECRET && env.GATEWAY_AUTH_SECRET.length > 0
      ? env.GATEWAY_AUTH_SECRET
      : randomBytes(32).toString("hex");
  const authApiKey =
    env.GATEWAY_API_KEY && env.GATEWAY_API_KEY.length > 0 ? env.GATEWAY_API_KEY : undefined;
  const openaiApiKey =
    env.OPENAI_API_KEY && env.OPENAI_API_KEY.length > 0 ? env.OPENAI_API_KEY : undefined;
  const anthropicApiKey =
    env.ANTHROPIC_API_KEY && env.ANTHROPIC_API_KEY.length > 0 ? env.ANTHROPIC_API_KEY : undefined;

  return {
    host: env.HOST ?? "127.0.0.1",
    port,
    logLevel: env.LOG_LEVEL ?? "info",
    authSecret,
    authApiKey,
    authTokenTtlSeconds: parsePositiveInt(
      env.GATEWAY_AUTH_TTL_SECONDS,
      3600,
      "GATEWAY_AUTH_TTL_SECONDS",
    ),
    transcriptionProvider: parseProvider(env.TRANSCRIPTION_PROVIDER),
    openaiApiKey,
    openaiBaseUrl: (env.OPENAI_BASE_URL || "https://api.openai.com").replace(/\/+$/, ""),
    openaiRealtimeUrl:
      env.OPENAI_REALTIME_URL || "wss://api.openai.com/v1/realtime?intent=transcription",
    openaiTranscriptionModel: env.OPENAI_TRANSCRIPTION_MODEL || "gpt-4o-transcribe",
    transcriptionTokenTtlSeconds: parsePositiveInt(
      env.TRANSCRIPTION_TOKEN_TTL_SECONDS,
      600,
      "TRANSCRIPTION_TOKEN_TTL_SECONDS",
    ),
    tokenRateLimitPerMinute: parsePositiveInt(
      env.TOKEN_RATE_LIMIT_PER_MINUTE,
      30,
      "TOKEN_RATE_LIMIT_PER_MINUTE",
    ),
    anthropicApiKey,
    anthropicBaseUrl: (env.ANTHROPIC_BASE_URL || "https://api.anthropic.com").replace(/\/+$/, ""),
    llmDefaultProvider: parseLlmProvider(env.LLM_DEFAULT_PROVIDER),
    modelUltraFast: env.MODEL_ULTRA_FAST || "gpt-4o-mini",
    modelBalanced: env.MODEL_BALANCED || "gpt-4o",
    modelAdvanced: env.MODEL_ADVANCED || "o3-mini",
    anthropicModelUltraFast: env.ANTHROPIC_MODEL_ULTRA_FAST || "claude-haiku-4-5",
    anthropicModelBalanced: env.ANTHROPIC_MODEL_BALANCED || "claude-sonnet-4-5",
    anthropicModelAdvanced: env.ANTHROPIC_MODEL_ADVANCED || "claude-sonnet-4-5",
  };
}
