import {
  constantTimeEqual,
  signSessionToken,
  verifySessionToken,
  type SessionTokenClaims,
} from "../../infrastructure/security/hmac-token.ts";

export interface IssuedAuthToken {
  token: string;
  expiresAt: number;
  tokenType: "Bearer";
}

export class AuthError extends Error {
  readonly statusCode: number;
  readonly code: string;

  constructor(code: string, message: string, statusCode: number) {
    super(message);
    this.name = "AuthError";
    this.code = code;
    this.statusCode = statusCode;
  }
}

export interface AuthServiceOptions {
  secret: string;
  apiKey?: string | undefined;
  ttlSeconds: number;
  now?: (() => number) | undefined;
}

export class AuthService {
  private readonly secret: string;
  private readonly apiKey: string | undefined;
  private readonly ttlSeconds: number;
  private readonly now: () => number;

  constructor(options: AuthServiceOptions) {
    this.secret = options.secret;
    this.apiKey = options.apiKey;
    this.ttlSeconds = options.ttlSeconds;
    this.now = options.now ?? (() => Date.now());
  }

  issueToken(providedApiKey?: string, subject?: string): IssuedAuthToken {
    if (this.apiKey !== undefined) {
      if (!providedApiKey || !constantTimeEqual(providedApiKey, this.apiKey)) {
        throw new AuthError("INVALID_API_KEY", "Invalid or missing API key", 401);
      }
    }
    const iat = this.now();
    const exp = iat + this.ttlSeconds * 1000;
    const cleanSubject = subject && subject.trim().length > 0 ? subject.trim() : "desktop-client";
    const token = signSessionToken(
      {
        sub: cleanSubject,
        iat,
        exp,
        scope: ["transcription:token"],
      },
      this.secret,
    );
    return { token, expiresAt: exp, tokenType: "Bearer" };
  }

  verifyAuthorizationHeader(header: string | undefined): SessionTokenClaims {
    if (!header) {
      throw new AuthError("UNAUTHORIZED", "Missing Authorization header", 401);
    }
    const match = /^Bearer\s+(\S+)$/i.exec(header.trim());
    if (!match?.[1]) {
      throw new AuthError("UNAUTHORIZED", "Invalid Authorization header format", 401);
    }
    const claims = verifySessionToken(match[1], this.secret, this.now());
    if (!claims) {
      throw new AuthError("UNAUTHORIZED", "Invalid or expired session token", 401);
    }
    return claims;
  }
}
