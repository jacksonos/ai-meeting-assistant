import { describe, expect, it, vi } from "vitest";
import { AnthropicLlmProvider } from "../src/providers/llm/anthropic/anthropic-llm-provider.ts";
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
