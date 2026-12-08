import { createHmac, timingSafeEqual } from "node:crypto";

export interface SessionTokenClaims {
  sub: string;
  iat: number;
  exp: number;
  scope: string[];
}

function signPart(encodedPayload: string, secret: string): string {
  return createHmac("sha256", secret).update(encodedPayload).digest("base64url");
}

export function constantTimeEqual(a: string, b: string): boolean {
  const bufA = Buffer.from(a, "utf8");
  const bufB = Buffer.from(b, "utf8");
  if (bufA.length !== bufB.length) return false;
  return timingSafeEqual(bufA, bufB);
}

/** Signs a compact HMAC-SHA256 bearer token (`payload.signature` in base64url). */
export function signSessionToken(claims: SessionTokenClaims, secret: string): string {
  const encodedPayload = Buffer.from(JSON.stringify(claims), "utf8").toString("base64url");
  const signature = signPart(encodedPayload, secret);
  return `${encodedPayload}.${signature}`;
}

/** Verifies signature, structure, and expiration (`exp` in Unix ms). */
export function verifySessionToken(
  token: string,
  secret: string,
  nowMs: number = Date.now(),
): SessionTokenClaims | null {
  const dotIndex = token.indexOf(".");
  if (dotIndex <= 0 || dotIndex !== token.lastIndexOf(".")) {
    return null;
  }
  const encodedPayload = token.slice(0, dotIndex);
  const signature = token.slice(dotIndex + 1);
  if (!encodedPayload || !signature) {
    return null;
  }
  const expectedSig = signPart(encodedPayload, secret);
  if (!constantTimeEqual(signature, expectedSig)) {
    return null;
  }
  try {
    const parsed = JSON.parse(
      Buffer.from(encodedPayload, "base64url").toString("utf8"),
    ) as Partial<SessionTokenClaims>;
    if (
      typeof parsed.sub !== "string" ||
      parsed.sub.length === 0 ||
      typeof parsed.iat !== "number" ||
      typeof parsed.exp !== "number" ||
      !Array.isArray(parsed.scope) ||
      !parsed.scope.every((s) => typeof s === "string")
    ) {
      return null;
    }
    if (parsed.exp <= nowMs) {
      return null;
    }
    return {
      sub: parsed.sub,
      iat: parsed.iat,
      exp: parsed.exp,
      scope: parsed.scope,
    };
  } catch {
    return null;
  }
}
