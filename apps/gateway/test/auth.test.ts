import { afterEach, describe, expect, it } from "vitest";
import { buildApp } from "../src/app.ts";
import { signSessionToken, verifySessionToken } from "../src/infrastructure/security/hmac-token.ts";

describe("HMAC session tokens", () => {
  const secret = "test-secret-key";

  it("signs and verifies a valid token", () => {
    const token = signSessionToken(
      { sub: "user-1", iat: 1_000, exp: 5_000, scope: ["transcription:token"] },
      secret,
    );
    const claims = verifySessionToken(token, secret, 2_000);
    expect(claims).toEqual({
      sub: "user-1",
      iat: 1_000,
      exp: 5_000,
      scope: ["transcription:token"],
    });
  });

  it("rejects tampered tokens", () => {
    const token = signSessionToken(
      { sub: "user-1", iat: 1_000, exp: 5_000, scope: ["transcription:token"] },
      secret,
    );
    const tampered = `${token.slice(0, -1)}X`;
    expect(verifySessionToken(tampered, secret, 2_000)).toBeNull();
  });

  it("rejects expired tokens", () => {
    const token = signSessionToken(
      { sub: "user-1", iat: 1_000, exp: 5_000, scope: ["transcription:token"] },
      secret,
    );
    expect(verifySessionToken(token, secret, 5_000)).toBeNull();
  });
});

describe("POST /v1/auth/token", () => {
  const apps: ReturnType<typeof buildApp>[] = [];
  afterEach(async () => {
    await Promise.all(apps.map((a) => a.close()));
    apps.length = 0;
  });

  it("issues a token in local-dev mode when GATEWAY_API_KEY is unset", async () => {
    const app = buildApp({ config: { authSecret: "s3cr3t", authApiKey: undefined } });
    apps.push(app);

    const res = await app.inject({ method: "POST", url: "/v1/auth/token", payload: {} });
    expect(res.statusCode).toBe(200);
    const body = res.json() as { token: string; tokenType: string; expiresAt: number };
    expect(body.tokenType).toBe("Bearer");
    expect(typeof body.token).toBe("string");
    expect(body.expiresAt).toBeGreaterThan(Date.now());
  });

  it("enforces GATEWAY_API_KEY when configured", async () => {
    const app = buildApp({ config: { authSecret: "s3cr3t", authApiKey: "my-secret-key" } });
    apps.push(app);

    const missing = await app.inject({ method: "POST", url: "/v1/auth/token", payload: {} });
    expect(missing.statusCode).toBe(401);

    const wrong = await app.inject({
      method: "POST",
      url: "/v1/auth/token",
      headers: { "x-api-key": "wrong" },
    });
    expect(wrong.statusCode).toBe(401);

    const ok = await app.inject({
      method: "POST",
      url: "/v1/auth/token",
      headers: { "x-api-key": "my-secret-key" },
    });
    expect(ok.statusCode).toBe(200);
  });
});
