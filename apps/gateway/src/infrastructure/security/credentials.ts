export type CredentialKey = "openai" | "anthropic" | "gemini" | "gatewayApiKey";

export interface CredentialStore {
  get(key: CredentialKey): string | undefined;
  has(key: CredentialKey): boolean;
  configuredProviders(): { openai: boolean; anthropic: boolean; gemini: boolean };
}

/**
 * In-memory credential store populated from environment config.
 * `toJSON()` is redacted so secrets are never serialized into logs or diagnostics.
 */
export class EnvCredentialStore implements CredentialStore {
  private readonly secrets = new Map<CredentialKey, string>();

  constructor(initial: Partial<Record<CredentialKey, string | undefined>>) {
    for (const [k, v] of Object.entries(initial) as [CredentialKey, string | undefined][]) {
      if (v && v.trim().length > 0) {
        this.secrets.set(k, v.trim());
      }
    }
  }

  get(key: CredentialKey): string | undefined {
    return this.secrets.get(key);
  }

  has(key: CredentialKey): boolean {
    return this.secrets.has(key);
  }

  configuredProviders(): { openai: boolean; anthropic: boolean; gemini: boolean } {
    return {
      openai: this.has("openai"),
      anthropic: this.has("anthropic"),
      gemini: this.has("gemini"),
    };
  }

  toJSON(): Record<CredentialKey, boolean> {
    return {
      openai: this.has("openai"),
      anthropic: this.has("anthropic"),
      gemini: this.has("gemini"),
      gatewayApiKey: this.has("gatewayApiKey"),
    };
  }
}
