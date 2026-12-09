import { describe, expect, it } from "vitest";
import { Ajv } from "ajv";
import schema from "../schemas/contracts.schema.json" with { type: "json" };
import type {
  CopilotEvent,
  ModelsResponse,
  SessionInfo,
  TranscriptionTokenRequest,
  TranscriptionTokenResponse,
  UsageSummary,
} from "../src/index.ts";

const ajv = new Ajv({ strict: true, allErrors: true });
ajv.addSchema(schema);
const validateEvent = ajv.getSchema(`${schema.$id}#/definitions/CopilotEvent`)!;
const validateTokenReq = ajv.getSchema(`${schema.$id}#/definitions/TranscriptionTokenRequest`)!;
const validateTokenRes = ajv.getSchema(`${schema.$id}#/definitions/TranscriptionTokenResponse`)!;
const validateModelsRes = ajv.getSchema(`${schema.$id}#/definitions/ModelsResponse`)!;
const validateSessionInfo = ajv.getSchema(`${schema.$id}#/definitions/SessionInfo`)!;
const validateUsageSummary = ajv.getSchema(`${schema.$id}#/definitions/UsageSummary`)!;

describe("contracts schema", () => {
  it("accepts a well-formed transcript event", () => {
    const event: CopilotEvent = {
      type: "transcript.delta",
      payload: {
        id: "seg-1",
        sessionId: "s-1",
        source: "system",
        text: "¿Cuál es el plazo?",
        timestamp: 1_700_000_000_000,
        status: "partial",
      },
    };
    expect(validateEvent(event)).toBe(true);
  });

  it("rejects an unknown event type", () => {
    expect(validateEvent({ type: "transcript.unknown", payload: {} })).toBe(false);
  });

  it("rejects a segment with an unknown source", () => {
    const event = {
      type: "transcript.final",
      payload: {
        id: "a",
        sessionId: "b",
        source: "speaker",
        text: "",
        timestamp: 0,
        status: "final",
      },
    };
    expect(validateEvent(event)).toBe(false);
  });

  it("validates TranscriptionTokenRequest and TranscriptionTokenResponse", () => {
    const req: TranscriptionTokenRequest = {
      sessionId: "sess-1",
      channel: "system",
      language: "auto",
      prompt: "Kubernetes, Fastify",
    };
    const res: TranscriptionTokenResponse = {
      provider: "openai",
      token: "ek_test_123",
      expiresAt: 1_700_000_600_000,
      endpoint: "wss://api.openai.com/v1/realtime?intent=transcription",
      model: "gpt-4o-transcribe",
      sampleRate: 24000,
    };
    const geminiRes: TranscriptionTokenResponse = {
      provider: "gemini",
      token: "auth_tokens/abc123",
      expiresAt: 1_700_000_600_000,
      endpoint:
        "wss://generativelanguage.googleapis.com/ws/google.ai.generativelanguage.v1beta.GenerativeService.BidiGenerateContentConstrained",
      model: "gemini-4-live",
      sampleRate: 24000,
    };
    expect(validateTokenReq(req)).toBe(true);
    expect(validateTokenRes(res)).toBe(true);
    expect(validateTokenRes(geminiRes)).toBe(true);
    expect(validateTokenReq({ sessionId: "", channel: "system" })).toBe(false);
    expect(validateTokenReq({ sessionId: "s", channel: "system", language: "fr" })).toBe(false);
  });

  it("validates ModelsResponse, SessionInfo, and UsageSummary", () => {
    const models: ModelsResponse = {
      models: [
        {
          id: "openai:gpt-4o-mini",
          provider: "openai",
          model: "gpt-4o-mini",
          profile: "ultra_fast",
          available: true,
        },
        {
          id: "gemini:gemini-3.8-flash",
          provider: "gemini",
          model: "gemini-3.8-flash",
          profile: "ultra_fast",
          available: true,
        },
      ],
    };
    const session: SessionInfo = {
      id: "sess-1",
      status: "active",
      startedAt: 1_700_000_000_000,
      segmentCount: 3,
    };
    const usage: UsageSummary = {
      subject: "desktop-client",
      transcriptionTokensIssued: 2,
      llmRequests: 1,
      inputTokens: 120,
      outputTokens: 45,
      estimatedCostUsd: 0.0005,
      latency: {
        llmTtft: { count: 1, p50Ms: 210, p95Ms: 210, maxMs: 210 },
      },
    };
    expect(validateModelsRes(models)).toBe(true);
    expect(validateSessionInfo(session)).toBe(true);
    expect(validateUsageSummary(usage)).toBe(true);
  });

  it("validates question and suggestion CopilotEvent variants", () => {
    const events: CopilotEvent[] = [
      {
        type: "question.detected",
        payload: {
          id: "q-1",
          sessionId: "s-1",
          text: "¿Cómo escalamos esto?",
          source: "system",
          timestamp: 1000,
          language: "es",
        },
      },
      {
        type: "suggestion.started",
        payload: {
          id: "sug-1",
          sessionId: "s-1",
          questionId: "q-1",
          style: "technical",
          depth: "medium",
          modelId: "openai:gpt-4o",
          status: "streaming",
          alternatives: [],
          timestamp: 1001,
        },
      },
      {
        type: "suggestion.delta",
        payload: {
          id: "sug-1",
          sessionId: "s-1",
          questionId: "q-1",
          delta: "[ALT 1] ",
          text: "[ALT 1] ",
          alternatives: [{ rank: 1, label: "Opción 1", text: "" }],
        },
      },
      {
        type: "suggestion.completed",
        payload: {
          id: "sug-1",
          sessionId: "s-1",
          questionId: "q-1",
          style: "technical",
          depth: "medium",
          modelId: "openai:gpt-4o",
          status: "completed",
          alternatives: [
            { rank: 1, label: "Opción 1", text: "Usar particionado horizontal." },
            { rank: 2, label: "Opción 2", text: "Añadir réplicas de lectura." },
            { rank: 3, label: "Opción 3", text: "Cachear en memoria." },
          ],
          timestamp: 1200,
        },
      },
      {
        type: "suggestion.cancelled",
        payload: {
          id: "sug-1",
          sessionId: "s-1",
          questionId: "q-1",
        },
      },
    ];
    for (const ev of events) {
      expect(validateEvent(ev)).toBe(true);
    }
  });
});
