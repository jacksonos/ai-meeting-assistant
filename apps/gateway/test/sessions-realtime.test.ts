import type { AddressInfo } from "node:net";
import type { CopilotEvent, SessionInfo, UsageSummary } from "@copilot/contracts";
import { afterEach, describe, expect, it } from "vitest";
import { buildApp } from "../src/app.ts";

describe("Sessions REST API & /v1/realtime WebSocket", () => {
  const apps: ReturnType<typeof buildApp>[] = [];

  afterEach(async () => {
    await Promise.all(apps.map((a) => a.close()));
    apps.length = 0;
  });

  async function issueToken(app: ReturnType<typeof buildApp>): Promise<string> {
    const res = await app.inject({
      method: "POST",
      url: "/v1/auth/token",
      payload: { subject: "desktop-ws" },
    });
    return (res.json() as { token: string }).token;
  }

  it("manages session lifecycle and clears segments on finish", async () => {
    const received: CopilotEvent[] = [];
    const app = buildApp({
      config: { authSecret: "ws-secret", transcriptionProvider: "fake" },
      onTranscript: (_subject, ev) => received.push(ev),
    });
    apps.push(app);

    const address = await app.listen({ host: "127.0.0.1", port: 0 });
    const port = (app.server.address() as AddressInfo).port;
    const token = await issueToken(app);

    // Create session
    const createdRes = await app.inject({
      method: "POST",
      url: "/v1/sessions",
      headers: { authorization: `Bearer ${token}` },
      payload: { id: "sess-ws-1" },
    });
    expect(createdRes.statusCode).toBe(201);
    expect((createdRes.json() as SessionInfo).status).toBe("active");

    // Unauthorized WebSocket is rejected (close code 1008)
    const unauthorizedClose = await new Promise<number>((resolve) => {
      const ws = new WebSocket(`ws://127.0.0.1:${port}/v1/realtime`);
      ws.addEventListener("close", (ev) => resolve(ev.code));
    });
    expect(unauthorizedClose).toBe(1008);

    // Authorized WebSocket streams delta -> final and invalid event
    const ws = new WebSocket(`${address.replace("http", "ws")}/v1/realtime?token=${token}`);
    await new Promise<void>((resolve, reject) => {
      ws.addEventListener("open", () => resolve());
      ws.addEventListener("error", (err) => reject(err));
    });

    ws.send(
      JSON.stringify({
        type: "transcript.delta",
        payload: {
          id: "system:1",
          sessionId: "sess-ws-1",
          source: "system",
          text: "Hola ",
          timestamp: 1000,
          status: "partial",
          language: "es",
        },
      }),
    );
    ws.send(
      JSON.stringify({
        type: "transcript.final",
        payload: {
          id: "system:1",
          sessionId: "sess-ws-1",
          source: "system",
          text: "Hola equipo",
          timestamp: 1000,
          status: "final",
          language: "es",
        },
      }),
    );

    // Invalid event triggers error CopilotEvent back
    const errorReply = await new Promise<CopilotEvent>((resolve) => {
      ws.addEventListener("message", (msg) => {
        resolve(JSON.parse(String(msg.data)) as CopilotEvent);
      });
      ws.send(JSON.stringify({ type: "transcript.final", payload: { bad: true } }));
    });
    expect(errorReply.type).toBe("error");
    ws.close();

    expect(received).toHaveLength(2);

    // Session shows 1 deduplicated segment (partial updated in place by final)
    const getRes = await app.inject({
      method: "GET",
      url: "/v1/sessions/sess-ws-1",
      headers: { authorization: `Bearer ${token}` },
    });
    expect(getRes.statusCode).toBe(200);
    expect((getRes.json() as SessionInfo).segmentCount).toBe(1);

    // Finish session clears segments
    const finishRes = await app.inject({
      method: "POST",
      url: "/v1/sessions/sess-ws-1/finish",
      headers: { authorization: `Bearer ${token}` },
    });
    expect(finishRes.statusCode).toBe(200);
    const finished = finishRes.json() as SessionInfo;
    expect(finished.status).toBe("finished");
    expect(finished.segmentCount).toBe(0);

    // Usage endpoint reports wsIngest latency
    const usageRes = await app.inject({
      method: "GET",
      url: "/v1/usage",
      headers: { authorization: `Bearer ${token}` },
    });
    expect(usageRes.statusCode).toBe(200);
    const usage = usageRes.json() as UsageSummary;
    expect(usage.latency.wsIngest?.count).toBe(2);
  });
});
