---
title: Eventos realtime (WebSocket)
source: §7.3
status: proposed
related: [contracts.md, rest.md]
---

# Eventos realtime

Endpoint: `wss://api.example.com/v1/realtime`

```typescript
type CopilotEvent =
  | { type: "transcript.delta"; payload: TranscriptSegment }
  | { type: "transcript.final"; payload: TranscriptSegment }
  | { type: "question.detected"; payload: Question }
  | { type: "suggestion.started"; payload: Suggestion }
  | { type: "suggestion.delta"; payload: SuggestionDelta }
  | { type: "suggestion.completed"; payload: Suggestion }
  | { type: "agent.started"; payload: AgentTask }
  | { type: "agent.progress"; payload: AgentProgress }
  | { type: "agent.completed"; payload: AgentResult }
  | { type: "error"; payload: ErrorInfo };
```

Con [ADR-012](../04-adr/ADR-012-direct-asr-ephemeral-token.md), el **escritorio** envía `transcript.delta`/`transcript.final` al gateway (generados a partir de su stream directo con el ASR), y el gateway emite el resto. Los eventos `agent.*` son post-v1 ([ADR-011](../04-adr/ADR-011-v1-fast-path-only.md)).

## Ciclo de vida

```text
transcript.delta* → transcript.final
        ↓
question.detected → suggestion.started → suggestion.delta* → suggestion.completed
        ↓ (opcional, con autorización explícita)
agent.started → agent.progress* → agent.completed
```

`error` puede emitirse en cualquier punto.

> Eventos que faltan (cancelación, aprobación de agente, secuencia para reconexión): ver [open-issues OI-08](../08-review/open-issues.md#oi-08).
