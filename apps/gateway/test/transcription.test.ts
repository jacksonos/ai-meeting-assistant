import { afterEach, describe, expect, it, vi } from "vitest";
import { buildApp } from "../src/app.ts";
import { OpenAiTranscriptionProvider } from "../src/providers/transcription/openai/openai-transcription-provider.ts";

describe("POST /v1/transcription/token", () => {
  const apps: ReturnType<typeof buildApp>[] = [];

  afterEach(async () => {
    await Promise.all(apps.map((a) => a.close()));
    apps.length = 0;
  });

  async function issueAuthToken(
    app: ReturnType<typeof buildApp>,
    apiKey?: string,
  ): Promise<string> {
    const res = await app.inject({
      method: "POST",
      url: "/v1/auth/token",
      ...(apiKey ? { headers: { "x-api-key": apiKey } } : {}),
      payload: { subject: "desktop-test" },
    });
    expect(res.statusCode).toBe(200);
    return (res.json() as { token: string }).token;
  }

  it("rejects unauthenticated requests with 401", async () => {
    const app = buildApp({
      config: { authSecret: "sec", transcriptionProvider: "fake" },
    });
    apps.push(app);

    const res = await app.inject({
      method: "POST",
      url: "/v1/transcription/token",
      payload: { sessionId: "s-1", channel: "system" },
    });
    expect(res.statusCode).toBe(401);
  });

  it("issues ephemeral tokens via OpenAI provider and omits language on auto", async () => {
    const fetchMock = vi.fn<typeof fetch>(async () => {
      return new Response(JSON.stringify({ value: "ek_openai_live", expires_at: 1_700_000_600 }), {
        status: 200,
        headers: { "Content-Type": "application/json" },
      });
    });

    const provider = new OpenAiTranscriptionProvider({
      apiKey: "sk-test",
      baseUrl: "https://api.openai.com",
      realtimeUrl: "wss://api.openai.com/v1/realtime?intent=transcription",
      model: "gpt-4o-transcribe",
      ttlSeconds: 600,
      fetchImpl: fetchMock,
    });

    const app = buildApp({
      config: { authSecret: "sec", authApiKey: "gw-key" },
      transcriptionProvider: provider,
    });
    apps.push(app);

    const authToken = await issueAuthToken(app, "gw-key");
    const res = await app.inject({
      method: "POST",
      url: "/v1/transcription/token",
      headers: { authorization: `Bearer ${authToken}` },
      payload: {
        sessionId: "sess-42",
        channel: "microphone",
        language: "auto",
        prompt: "  Kubernetes, Fastify  ",
      },
    });

    expect(res.statusCode).toBe(200);
    expect(res.json()).toEqual({
      provider: "openai",
      token: "ek_openai_live",
      expiresAt: 1_700_000_600_000,
      endpoint: "wss://api.openai.com/v1/realtime?intent=transcription",
      model: "gpt-4o-transcribe",
      sampleRate: 24_000,
    });

    expect(fetchMock).toHaveBeenCalledTimes(1);
    const [url, init] = fetchMock.mock.calls[0]!;
    expect(url).toBe("https://api.openai.com/v1/realtime/client_secrets");
    const sent = JSON.parse(String(init?.body)) as {
      session: {
        type: string;
        audio: {
          input: {
            transcription: { model: string; language?: string; prompt?: string };
          };
        };
      };
    };
    expect(sent.session.type).toBe("transcription");
    expect(sent.session.audio.input.transcription.model).toBe("gpt-4o-transcribe");
    expect(sent.session.audio.input.transcription.language).toBeUndefined();
    expect(sent.session.audio.input.transcription.prompt).toBe("Kubernetes, Fastify");
  });

  it("passes explicit language when es or en is selected", async () => {
    const fetchMock = vi.fn<typeof fetch>(async () => {
      return new Response(JSON.stringify({ value: "ek_es", expires_at: 1_700_000_600 }), {
        status: 200,
        headers: { "Content-Type": "application/json" },
      });
    });
    const provider = new OpenAiTranscriptionProvider({
      apiKey: "sk-test",
      baseUrl: "https://api.openai.com",
      realtimeUrl: "wss://api.openai.com/v1/realtime?intent=transcription",
      model: "gpt-4o-mini-transcribe",
      ttlSeconds: 600,
      fetchImpl: fetchMock,
    });
    const app = buildApp({ config: { authSecret: "sec" }, transcriptionProvider: provider });
    apps.push(app);

    const authToken = await issueAuthToken(app);
    const res = await app.inject({
      method: "POST",
      url: "/v1/transcription/token",
      headers: { authorization: `Bearer ${authToken}` },
      payload: { sessionId: "sess-1", channel: "system", language: "es" },
    });
    expect(res.statusCode).toBe(200);
    const sent = JSON.parse(String(fetchMock.mock.calls[0]![1]?.body)) as {
      session: { audio: { input: { transcription: { language?: string } } } };
    };
    expect(sent.session.audio.input.transcription.language).toBe("es");
  });

  it("returns 503 when OPENAI_API_KEY is missing", async () => {
    const app = buildApp({
      config: { authSecret: "sec", transcriptionProvider: "openai", openaiApiKey: undefined },
    });
    apps.push(app);

    const authToken = await issueAuthToken(app);
    const res = await app.inject({
      method: "POST",
      url: "/v1/transcription/token",
      headers: { authorization: `Bearer ${authToken}` },
      payload: { sessionId: "sess-1", channel: "system" },
    });
    expect(res.statusCode).toBe(503);
    expect((res.json() as { code: string }).code).toBe("PROVIDER_NOT_CONFIGURED");
  });

  it("returns 502 on upstream failure without leaking credentials", async () => {
    const provider = new OpenAiTranscriptionProvider({
      apiKey: "sk-top-secret-value",
      baseUrl: "https://api.openai.com",
      realtimeUrl: "wss://api.openai.com/v1/realtime?intent=transcription",
      model: "gpt-4o-transcribe",
      ttlSeconds: 600,
      fetchImpl: async () => new Response("upstream error", { status: 500 }),
    });
    const app = buildApp({ config: { authSecret: "sec" }, transcriptionProvider: provider });
    apps.push(app);

    const authToken = await issueAuthToken(app);
    const res = await app.inject({
      method: "POST",
      url: "/v1/transcription/token",
      headers: { authorization: `Bearer ${authToken}` },
      payload: { sessionId: "sess-1", channel: "system" },
    });
    expect(res.statusCode).toBe(502);
    expect(res.body).not.toContain("sk-top-secret-value");
  });

  it("validates channel and prompt length", async () => {
    const app = buildApp({ config: { authSecret: "sec", transcriptionProvider: "fake" } });
    apps.push(app);
    const authToken = await issueAuthToken(app);

    const badChannel = await app.inject({
      method: "POST",
      url: "/v1/transcription/token",
      headers: { authorization: `Bearer ${authToken}` },
      payload: { sessionId: "s-1", channel: "speaker" },
    });
    expect(badChannel.statusCode).toBe(400);

    const longPrompt = await app.inject({
      method: "POST",
      url: "/v1/transcription/token",
      headers: { authorization: `Bearer ${authToken}` },
      payload: { sessionId: "s-1", channel: "system", prompt: "x".repeat(1001) },
    });
    expect(longPrompt.statusCode).toBe(400);
  });

  it("enforces rate limiting with 429", async () => {
    const app = buildApp({
      config: { authSecret: "sec", transcriptionProvider: "fake", tokenRateLimitPerMinute: 2 },
      now: () => 1_700_000_000_000,
    });
    apps.push(app);
    const authToken = await issueAuthToken(app);

    for (let i = 0; i < 2; i++) {
      const ok = await app.inject({
        method: "POST",
        url: "/v1/transcription/token",
        headers: { authorization: `Bearer ${authToken}` },
        payload: { sessionId: "s-1", channel: "system" },
      });
      expect(ok.statusCode).toBe(200);
    }

    const limited = await app.inject({
      method: "POST",
      url: "/v1/transcription/token",
      headers: { authorization: `Bearer ${authToken}` },
      payload: { sessionId: "s-1", channel: "microphone" },
    });
    expect(limited.statusCode).toBe(429);
    expect((limited.json() as { retryable: boolean }).retryable).toBe(true);
  });
});
