import { afterEach, describe, expect, it } from "vitest";
import { buildApp } from "../src/app.ts";
import { loadConfig } from "../src/config.ts";

describe("gateway app", () => {
  const app = buildApp();
  afterEach(async () => {
    await app.close();
  });

  it("GET /health returns ok", async () => {
    const res = await app.inject({ method: "GET", url: "/health" });
    expect(res.statusCode).toBe(200);
    expect(res.json()).toEqual({ status: "ok", version: "0.1.0" });
  });
});

describe("loadConfig", () => {
  it("uses safe defaults", () => {
    const cfg = loadConfig({});
    expect(cfg.host).toBe("127.0.0.1");
    expect(cfg.port).toBe(8080);
    expect(cfg.logLevel).toBe("info");
    expect(cfg.authSecret.length).toBeGreaterThanOrEqual(32);
    expect(cfg.authApiKey).toBeUndefined();
    expect(cfg.transcriptionProvider).toBe("openai");
    expect(cfg.openaiTranscriptionModel).toBe("gpt-4o-transcribe");
    expect(cfg.tokenRateLimitPerMinute).toBe(30);
  });

  it("rejects an invalid port", () => {
    expect(() => loadConfig({ PORT: "abc" })).toThrow(/Invalid PORT/);
  });

  it("rejects an invalid transcription provider", () => {
    expect(() => loadConfig({ TRANSCRIPTION_PROVIDER: "other" })).toThrow(
      /Invalid TRANSCRIPTION_PROVIDER/,
    );
  });

  it("supports Gemini defaults and GOOGLE_API_KEY fallback", () => {
    const cfg = loadConfig({
      GOOGLE_API_KEY: "gem-fallback",
      TRANSCRIPTION_PROVIDER: "gemini",
      LLM_DEFAULT_PROVIDER: "gemini",
    });
    expect(cfg.geminiApiKey).toBe("gem-fallback");
    expect(cfg.geminiApiVersion).toBe("v1beta");
    expect(cfg.geminiTranscriptionModel).toBe("gemini-4-live");
    expect(cfg.transcriptionProvider).toBe("gemini");
    expect(cfg.llmDefaultProvider).toBe("gemini");
    expect(cfg.geminiRealtimeUrl).toContain("BidiGenerateContentConstrained");
  });
});
