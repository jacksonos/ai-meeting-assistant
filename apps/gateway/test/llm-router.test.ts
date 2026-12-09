import { afterEach, describe, expect, it } from "vitest";
import { buildApp } from "../src/app.ts";
import { loadConfig } from "../src/config.ts";
import { LatencyTracker } from "../src/infrastructure/logging/latency-metrics.ts";
import { EnvCredentialStore } from "../src/infrastructure/security/credentials.ts";
import { LlmRouter } from "../src/modules/llm-router/router.ts";
import { UsageService } from "../src/modules/usage/service.ts";
import type { LLMEvent, LLMProvider } from "../src/providers/llm/llm.interface.ts";

class StubProvider implements LLMProvider {
  readonly id;
  readonly isConfigured;
  private readonly events: LLMEvent[];

  constructor(id: "openai" | "anthropic" | "gemini", isConfigured: boolean, events: LLMEvent[]) {
    this.id = id;
    this.isConfigured = isConfigured;
    this.events = events;
  }

  async *generate(): AsyncIterable<LLMEvent> {
    for (const ev of this.events) {
      yield ev;
    }
  }

  async cancel(): Promise<void> {}
}

describe("EnvCredentialStore", () => {
  it("redacts raw secrets in toJSON()", () => {
    const store = new EnvCredentialStore({
      openai: "sk-secret-openai",
      anthropic: undefined,
      gemini: "gem-secret",
      gatewayApiKey: "gw-secret",
    });
    expect(store.configuredProviders()).toEqual({ openai: true, anthropic: false, gemini: true });
    const serialized = JSON.stringify(store);
    expect(serialized).not.toContain("sk-secret-openai");
    expect(serialized).not.toContain("gem-secret");
    expect(serialized).not.toContain("gw-secret");
    expect(JSON.parse(serialized)).toEqual({
      openai: true,
      anthropic: false,
      gemini: true,
      gatewayApiKey: true,
    });
  });
});

describe("LlmRouter", () => {
  it("falls back to secondary provider when primary fails before first token", async () => {
    const latency = new LatencyTracker();
    const usage = new UsageService(latency);
    const config = loadConfig({});

    const primary = new StubProvider("openai", true, [
      { type: "error", code: "UPSTREAM_ERROR", message: "503", retryable: true },
    ]);
    const fallback = new StubProvider("anthropic", true, [
      { type: "delta", text: "Fallback OK" },
      {
        type: "completed",
        text: "Fallback OK",
        usage: { inputTokens: 100, outputTokens: 20 },
        ttftMs: 42,
        totalMs: 90,
      },
    ]);

    const router = new LlmRouter([primary, fallback], config, usage, latency);
    const out: LLMEvent[] = [];
    for await (const ev of router.generate({
      requestId: "req-1",
      subject: "user-1",
      profile: "balanced",
      messages: [{ role: "user", content: "Hello" }],
    })) {
      out.push(ev);
    }

    expect(out).toHaveLength(2);
    expect(out[0]).toEqual({ type: "delta", text: "Fallback OK" });
    expect(out[1]?.type).toBe("completed");

    const summary = usage.getSummary("user-1");
    expect(summary.llmRequests).toBe(1);
    expect(summary.inputTokens).toBe(100);
    expect(summary.outputTokens).toBe(20);
    expect(summary.estimatedCostUsd).toBeGreaterThan(0);
    expect(summary.latency.llmTtft?.count).toBe(1);
    expect(summary.latency.llmTotal?.count).toBe(1);
  });

  const apps: ReturnType<typeof buildApp>[] = [];
  afterEach(async () => {
    await Promise.all(apps.map((a) => a.close()));
    apps.length = 0;
  });

  it("GET /v1/models reflects live provider availability", async () => {
    const app = buildApp({
      config: {
        authSecret: "sec",
        openaiApiKey: "sk-openai",
        anthropicApiKey: undefined,
        geminiApiKey: "gem-key",
      },
    });
    apps.push(app);

    const auth = await app.inject({ method: "POST", url: "/v1/auth/token", payload: {} });
    const { token } = auth.json() as { token: string };

    const res = await app.inject({
      method: "GET",
      url: "/v1/models",
      headers: { authorization: `Bearer ${token}` },
    });
    expect(res.statusCode).toBe(200);
    const body = res.json() as {
      models: Array<{ provider: string; available: boolean }>;
    };
    expect(body.models.some((m) => m.provider === "openai" && m.available)).toBe(true);
    expect(body.models.some((m) => m.provider === "anthropic" && !m.available)).toBe(true);
    expect(body.models.some((m) => m.provider === "gemini" && m.available)).toBe(true);
  });

  it("prefers Gemini when LLM_DEFAULT_PROVIDER=gemini", async () => {
    const config = loadConfig({ LLM_DEFAULT_PROVIDER: "gemini" });
    const gemini = new StubProvider("gemini", true, [
      { type: "delta", text: "Desde Gemini" },
      {
        type: "completed",
        text: "Desde Gemini",
        usage: { inputTokens: 10, outputTokens: 5 },
        ttftMs: 12,
        totalMs: 25,
      },
    ]);
    const openai = new StubProvider("openai", true, [{ type: "delta", text: "Desde OpenAI" }]);

    const router = new LlmRouter([openai, gemini], config);
    const out: LLMEvent[] = [];
    for await (const ev of router.generate({
      requestId: "req-gem",
      subject: "user-gem",
      profile: "ultra_fast",
      messages: [{ role: "user", content: "Hola" }],
    })) {
      out.push(ev);
    }
    expect(out[0]).toEqual({ type: "delta", text: "Desde Gemini" });
  });
});
