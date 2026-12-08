import { describe, expect, it } from "vitest";
import { Ajv } from "ajv";
import schema from "../schemas/contracts.schema.json" with { type: "json" };
import type {
  CopilotEvent,
  TranscriptionTokenRequest,
  TranscriptionTokenResponse,
} from "../src/index.ts";

const ajv = new Ajv({ strict: true, allErrors: true });
ajv.addSchema(schema);
const validateEvent = ajv.getSchema(`${schema.$id}#/definitions/CopilotEvent`)!;
const validateTokenReq = ajv.getSchema(`${schema.$id}#/definitions/TranscriptionTokenRequest`)!;
const validateTokenRes = ajv.getSchema(`${schema.$id}#/definitions/TranscriptionTokenResponse`)!;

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
    expect(validateTokenReq(req)).toBe(true);
    expect(validateTokenRes(res)).toBe(true);
    expect(validateTokenReq({ sessionId: "", channel: "system" })).toBe(false);
    expect(validateTokenReq({ sessionId: "s", channel: "system", language: "fr" })).toBe(false);
  });
});
