import { describe, expect, it, vi } from "vitest";
import { AnthropicLlmProvider } from "../src/providers/llm/anthropic/anthropic-llm-provider.ts";
import { GeminiLlmProvider } from "../src/providers/llm/gemini/gemini-llm-provider.ts";
import { OpenAiLlmProvider } from "../src/providers/llm/openai/openai-llm-provider.ts";
import type { LLMEvent } from "../src/providers/llm/llm.interface.ts";

function sseResponse(lines: string[], status = 200): Response {
  const encoder = new TextEncoder();
  const stream = new ReadableStream<Uint8Array>({
    start(controller) {
      controller.enqueue(encoder.encode(lines.join("\n")));
      controller.close();
    },
  });
  return new Response(stream, {
    status,
    headers: { "Content-Type": "text/event-stream" },
  });
}

async function collect(iter: AsyncIterable<LLMEvent>): Promise<LLMEvent[]> {
  const out: LLMEvent[] = [];
  for await (const ev of iter) out.push(ev);
  return out;
}

describe("OpenAiLlmProvider", () => {
  it("streams deltas and completed usage from SSE", async () => {
    const fetchMock = vi.fn<typeof fetch>(async () =>
      sseResponse([
        'data: {"choices":[{"delta":{"content":"Hola "}}]}',
        "",
        'data: {"choices":[{"delta":{"content":"mundo"}}]}',
        "",
        'data: {"choices":[],"usage":{"prompt_tokens":12,"completion_tokens":5}}',
        "",
        "data: [DONE]",
        "",
      ]),
    );

    const provider = new OpenAiLlmProvider({
      apiKey: "sk-openai-secret",
      baseUrl: "https://api.openai.com",
      fetchImpl: fetchMock,
    });
    expect(provider.isConfigured).toBe(true);

    const events = await collect(
      provider.generate({
        requestId: "r1",
        model: "gpt-4o-mini",
        systemPrompt: "Be brief",
        messages: [{ role: "user", content: "Hi" }],
      }),
    );

    expect(events[0]).toEqual({ type: "delta", text: "Hola " });
    expect(events[1]).toEqual({ type: "delta", text: "mundo" });
    expect(events[2]?.type).toBe("completed");
    if (events[2]?.type === "completed") {
      expect(events[2].text).toBe("Hola mundo");
      expect(events[2].usage).toEqual({ inputTokens: 12, outputTokens: 5 });
    }
  });

  it("reports PROVIDER_NOT_CONFIGURED when apiKey is missing", async () => {
    const provider = new OpenAiLlmProvider({ baseUrl: "https://api.openai.com" });
    expect(provider.isConfigured).toBe(false);
    const events = await collect(
      provider.generate({
        requestId: "r2",
        model: "gpt-4o-mini",
        messages: [{ role: "user", content: "Hi" }],
      }),
    );
    expect(events).toEqual([
      {
        type: "error",
        code: "PROVIDER_NOT_CONFIGURED",
        message: "OpenAI API key is not configured",
        retryable: false,
      },
    ]);
  });
});

describe("AnthropicLlmProvider", () => {
  it("streams deltas and token usage from Anthropic SSE", async () => {
    const fetchMock = vi.fn<typeof fetch>(async () =>
      sseResponse([
        "event: message_start",
        'data: {"type":"message_start","message":{"usage":{"input_tokens":20}}}',
        "",
        "event: content_block_delta",
        'data: {"type":"content_block_delta","delta":{"type":"text_delta","text":"Claro, "}}',
        "",
        "event: content_block_delta",
        'data: {"type":"content_block_delta","delta":{"type":"text_delta","text":"listo."}}',
        "",
        "event: message_delta",
        'data: {"type":"message_delta","usage":{"output_tokens":7}}',
        "",
        "event: message_stop",
        'data: {"type":"message_stop"}',
        "",
      ]),
    );

    const provider = new AnthropicLlmProvider({
      apiKey: "sk-ant-secret",
      baseUrl: "https://api.anthropic.com",
      fetchImpl: fetchMock,
    });

    const events = await collect(
      provider.generate({
        requestId: "r3",
        model: "claude-sonnet-4-5",
        messages: [{ role: "user", content: "Ping" }],
      }),
    );

    expect(events[0]).toEqual({ type: "delta", text: "Claro, " });
    expect(events[1]).toEqual({ type: "delta", text: "listo." });
    expect(events[2]?.type).toBe("completed");
    if (events[2]?.type === "completed") {
      expect(events[2].text).toBe("Claro, listo.");
      expect(events[2].usage).toEqual({ inputTokens: 20, outputTokens: 7 });
    }
  });
});

describe("GeminiLlmProvider", () => {
  it("streams deltas, skips thought parts, and extracts usageMetadata from SSE", async () => {
    const fetchMock = vi.fn<typeof fetch>(async (url, init) => {
      expect(String(url)).toBe(
        "https://generativelanguage.googleapis.com/v1beta/models/gemini-3.8-flash:streamGenerateContent?alt=sse",
      );
      expect((init?.headers as Record<string, string>)["x-goog-api-key"]).toBe("gem-secret");
      return sseResponse([
        'data: {"candidates":[{"content":{"parts":[{"text":"Internal thought","thought":true},{"text":"Hola "}]}}]}',
        "",
        'data: {"candidates":[{"content":{"parts":[{"text":"Gemini"}]}}],"usageMetadata":{"promptTokenCount":15,"candidatesTokenCount":8}}',
        "",
      ]);
    });

    const provider = new GeminiLlmProvider({
      apiKey: "gem-secret",
      baseUrl: "https://generativelanguage.googleapis.com",
      fetchImpl: fetchMock,
    });
    expect(provider.isConfigured).toBe(true);

    const events = await collect(
      provider.generate({
        requestId: "r-gem-1",
        model: "models/gemini-3.8-flash",
        systemPrompt: "Be concise",
        messages: [{ role: "user", content: "Hi" }],
        maxTokens: 200,
      }),
    );

    expect(events[0]).toEqual({ type: "delta", text: "Hola " });
    expect(events[1]).toEqual({ type: "delta", text: "Gemini" });
    expect(events[2]?.type).toBe("completed");
    if (events[2]?.type === "completed") {
      expect(events[2].text).toBe("Hola Gemini");
      expect(events[2].usage).toEqual({ inputTokens: 15, outputTokens: 8 });
    }
  });

  it("reports PROVIDER_NOT_CONFIGURED and retryable HTTP errors", async () => {
    const unconfigured = new GeminiLlmProvider({
      baseUrl: "https://generativelanguage.googleapis.com",
    });
    expect(unconfigured.isConfigured).toBe(false);
    const errEvents = await collect(
      unconfigured.generate({
        requestId: "r-gem-2",
        model: "gemini-3.8-flash",
        messages: [{ role: "user", content: "Hi" }],
      }),
    );
    expect(errEvents).toEqual([
      {
        type: "error",
        code: "PROVIDER_NOT_CONFIGURED",
        message: "Gemini API key is not configured",
        retryable: false,
      },
    ]);

    const rateLimited = new GeminiLlmProvider({
      apiKey: "gem-secret",
      baseUrl: "https://generativelanguage.googleapis.com",
      fetchImpl: vi.fn<typeof fetch>(async () => new Response("rate limited", { status: 429 })),
    });
    const retryEvents = await collect(
      rateLimited.generate({
        requestId: "r-gem-3",
        model: "gemini-3.8-flash",
        messages: [{ role: "user", content: "Hi" }],
      }),
    );
    expect(retryEvents).toEqual([
      {
        type: "error",
        code: "UPSTREAM_ERROR",
        message: "Gemini streamGenerateContent returned HTTP 429: rate limited",
        retryable: true,
      },
    ]);

    const overloadedFetch = vi
      .fn<typeof fetch>()
      .mockResolvedValueOnce(new Response("overloaded", { status: 503 }))
      .mockResolvedValueOnce(new Response("overloaded", { status: 503 }));
    const overloaded = new GeminiLlmProvider({
      apiKey: "gem-secret",
      baseUrl: "https://generativelanguage.googleapis.com",
      fetchImpl: overloadedFetch,
    });
    const overloadedEvents = await collect(
      overloaded.generate({
        requestId: "r-gem-4",
        model: "gemini-3.8-flash",
        messages: [{ role: "user", content: "Hi" }],
      }),
    );
    expect(overloadedFetch).toHaveBeenCalledTimes(2);
    expect(overloadedEvents).toEqual([
      {
        type: "error",
        code: "UPSTREAM_ERROR",
        message: "Gemini streamGenerateContent returned HTTP 503: overloaded",
        retryable: true,
      },
    ]);
  });
});
