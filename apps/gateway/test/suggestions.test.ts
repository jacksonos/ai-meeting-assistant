import type { CopilotEvent, Suggestion } from "@copilot/contracts";
import { afterEach, describe, expect, it } from "vitest";
import { buildApp } from "../src/app.ts";
import { buildSuggestionPrompt } from "../src/modules/context/context-builder.ts";
import { parseAlternatives } from "../src/modules/suggestions/alternative-parser.ts";
import { QuestionDetector } from "../src/modules/suggestions/question-detector.ts";
import { FakeLlmProvider } from "../src/providers/llm/fake/fake-llm-provider.ts";

describe("QuestionDetector", () => {
  it("detects bilingual ES/EN questions only on remote final segments and deduplicates", () => {
    let now = 1_000;
    const detector = new QuestionDetector({ cooldownMs: 5000, now: () => now });

    // Ignores partial and microphone
    expect(
      detector.detect({
        id: "1",
        sessionId: "s1",
        source: "system",
        text: "¿Cuál es el plan?",
        timestamp: 100,
        status: "partial",
      }),
    ).toBeNull();
    expect(
      detector.detect({
        id: "2",
        sessionId: "s1",
        source: "microphone",
        text: "What do you think?",
        timestamp: 100,
        status: "final",
      }),
    ).toBeNull();

    // Detects Spanish question
    const q1 = detector.detect({
      id: "3",
      sessionId: "s1",
      source: "system",
      text: "¿Cómo manejamos la latencia?",
      timestamp: 200,
      status: "final",
      language: "es",
    });
    expect(q1?.text).toBe("¿Cómo manejamos la latencia?");

    // Deduplicates within cooldown
    now = 3_000;
    expect(
      detector.detect({
        id: "4",
        sessionId: "s1",
        source: "system",
        text: "Cómo manejamos la latencia",
        timestamp: 300,
        status: "final",
      }),
    ).toBeNull();

    // Triggers again after cooldown
    now = 7_000;
    expect(
      detector.detect({
        id: "5",
        sessionId: "s1",
        source: "system",
        text: "Could you explain the deployment plan?",
        timestamp: 400,
        status: "final",
        language: "en",
      })?.text,
    ).toBe("Could you explain the deployment plan?");
  });
});

describe("parseAlternatives & buildSuggestionPrompt", () => {
  it("extracts 3 ranked alternatives and injects user knowledge", () => {
    const alts = parseAlternatives(
      "[ALT 1] Usar caché local.\n[ALT 2] Escalar horizontalmente.\n[ALT 3] Reducir payload.",
    );
    expect(alts).toEqual([
      { rank: 1, label: "Opción 1", text: "Usar caché local." },
      { rank: 2, label: "Opción 2", text: "Escalar horizontalmente." },
      { rank: 3, label: "Opción 3", text: "Reducir payload." },
    ]);

    const prompt = buildSuggestionPrompt({
      segments: [],
      knowledge: [{ id: "k1", category: "stack", content: "Usamos Fastify 5", updatedAt: 1 }],
      questionText: "¿Qué framework usamos?",
      style: "executive",
      depth: "short",
      language: "es",
    });
    expect(prompt.systemPrompt).toContain("business impact");
    expect(prompt.userPrompt).toContain("Usamos Fastify 5");
  });
});

describe("Suggestion Engine REST & WebSocket streaming", () => {
  const apps: ReturnType<typeof buildApp>[] = [];

  afterEach(async () => {
    await Promise.all(apps.map((a) => a.close()));
    apps.length = 0;
  });

  async function issueToken(app: ReturnType<typeof buildApp>): Promise<string> {
    const res = await app.inject({
      method: "POST",
      url: "/v1/auth/token",
      payload: { subject: "desktop-sug" },
    });
    return (res.json() as { token: string }).token;
  }

  it("streams 3 alternatives over /v1/realtime when a remote question arrives and supports knowledge CRUD", async () => {
    const fakeLlm = new FakeLlmProvider({
      chunks: [
        "[ALT 1] Respuesta técnica directa.\n",
        "[ALT 2] Respuesta ejecutiva breve.\n",
        "[ALT 3] Respuesta explicativa.",
      ],
    });
    const app = buildApp({
      config: { authSecret: "sug-sec", llmDefaultProvider: "fake" },
      llmProviders: [fakeLlm],
    });
    apps.push(app);

    const address = await app.listen({ host: "127.0.0.1", port: 0 });
    const token = await issueToken(app);

    // User knowledge CRUD
    const putK = await app.inject({
      method: "PUT",
      url: "/v1/knowledge/arch-1",
      headers: { authorization: `Bearer ${token}` },
      payload: { category: "project", content: "Backend en Fastify + Rust" },
    });
    expect(putK.statusCode).toBe(200);

    const getK = await app.inject({
      method: "GET",
      url: "/v1/knowledge",
      headers: { authorization: `Bearer ${token}` },
    });
    expect((getK.json() as { items: unknown[] }).items).toHaveLength(1);

    // Connect WebSocket
    const ws = new WebSocket(`${address.replace("http", "ws")}/v1/realtime?token=${token}`);
    await new Promise<void>((resolve) => ws.addEventListener("open", () => resolve()));

    const received: CopilotEvent[] = [];
    const completedPromise = new Promise<void>((resolve) => {
      ws.addEventListener("message", (msg) => {
        const ev = JSON.parse(String(msg.data)) as CopilotEvent;
        received.push(ev);
        if (ev.type === "suggestion.completed") resolve();
      });
    });

    ws.send(
      JSON.stringify({
        type: "transcript.final",
        payload: {
          id: "system:q1",
          sessionId: "sess-sug-1",
          source: "system",
          text: "¿Cómo está construido el backend?",
          timestamp: 1000,
          status: "final",
          language: "es",
        },
      }),
    );

    await completedPromise;
    ws.close();

    expect(received.some((e) => e.type === "question.detected")).toBe(true);
    expect(received.some((e) => e.type === "suggestion.started")).toBe(true);
    expect(received.some((e) => e.type === "suggestion.delta")).toBe(true);
    const completed = received.find((e) => e.type === "suggestion.completed");
    expect(completed?.type).toBe("suggestion.completed");
    if (completed?.type === "suggestion.completed") {
      expect(completed.payload.alternatives).toHaveLength(3);
    }

    const delK = await app.inject({
      method: "DELETE",
      url: "/v1/knowledge/arch-1",
      headers: { authorization: `Bearer ${token}` },
    });
    expect(delK.statusCode).toBe(200);
  });

  it("cancels in-flight suggestion when cancelled or superseded", async () => {
    const slowLlm = new FakeLlmProvider({
      chunks: ["[ALT 1] Slow 1 ", "[ALT 2] Slow 2 ", "[ALT 3] Slow 3"],
      delayMs: 80,
    });
    const app = buildApp({
      config: { authSecret: "sug-sec-2", llmDefaultProvider: "fake" },
      llmProviders: [slowLlm],
    });
    apps.push(app);

    const address = await app.listen({ host: "127.0.0.1", port: 0 });
    const token = await issueToken(app);

    const ws = new WebSocket(`${address.replace("http", "ws")}/v1/realtime?token=${token}`);
    await new Promise<void>((resolve) => ws.addEventListener("open", () => resolve()));

    const cancelledPromise = new Promise<CopilotEvent>((resolve) => {
      ws.addEventListener("message", (msg) => {
        const ev = JSON.parse(String(msg.data)) as CopilotEvent;
        if (ev.type === "suggestion.cancelled") resolve(ev);
      });
    });

    // Update preferences
    const prefRes = await app.inject({
      method: "PUT",
      url: "/v1/suggestions/preferences",
      headers: { authorization: `Bearer ${token}` },
      payload: { style: "brief", depth: "short" },
    });
    expect(prefRes.statusCode).toBe(200);

    // Start slow suggestion
    const firstReq = app.inject({
      method: "POST",
      url: "/v1/suggestions",
      headers: { authorization: `Bearer ${token}` },
      payload: { sessionId: "sess-cancel", question: "¿Cuánto tarda?" },
    });

    // Give it 30ms to start streaming, then cancel it
    await new Promise((r) => setTimeout(r, 30));
    const cancelRes = await app.inject({
      method: "POST",
      url: "/v1/suggestions/sess-cancel/cancel",
      headers: { authorization: `Bearer ${token}` },
    });
    expect(cancelRes.statusCode).toBe(200);
    expect((cancelRes.json() as { cancelled: boolean }).cancelled).toBe(true);

    const cancelledEvent = await cancelledPromise;
    expect(cancelledEvent.type).toBe("suggestion.cancelled");

    const firstRes = await firstReq;
    expect((firstRes.json() as Suggestion).status).toBe("cancelled");
    ws.close();
  });
});
