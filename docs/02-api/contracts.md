---
title: Contratos compartidos (TypeScript)
source: §4.3, §6.1, §6.3, §7.3
status: proposed
related: [realtime-events.md, rest.md]
target_package: packages/contracts
---

# Contratos compartidos

> **Fuente de verdad ([ADR-013](../04-adr/ADR-013-json-schema-contracts.md)):** los mensajes y datos se definen en JSON Schema en `packages/contracts/schemas/`, y a partir de ahí se generan los tipos TS y Rust. Los bloques TypeScript de abajo son la especificación de diseño. Las interfaces de comportamiento (`LLMProvider`, `AgentAdapter`) se quedan como código.

Fuente única de los contratos definidos en el plan. El frontend permanece desacoplado de los proveedores de IA mediante estos contratos. Mantenerlos compartidos entre desktop y gateway.

## TranscriptSegment

```typescript
interface TranscriptSegment {
  id: string;
  sessionId: string;
  source: "system" | "microphone";
  text: string;
  timestamp: number;
  status: "partial" | "final";
  language?: string;
}
```

Los eventos parciales y finales actualizan el mismo segmento por `id`.

## LLMProvider

```typescript
interface LLMProvider {
  generate(input: GenerateRequest): AsyncIterable<LLMEvent>;
  cancel(requestId: string): Promise<void>;
}
```

## AgentAdapter

> Post-v1 ([ADR-011](../04-adr/ADR-011-v1-fast-path-only.md)).

```typescript
interface AgentAdapter {
  id: string;
  name: string;
  capabilities: AgentCapability[];

  connect(): Promise<void>;

  execute(request: AgentRequest): AsyncIterable<AgentEvent>;

  cancel(taskId: string): Promise<void>;

  disconnect(): Promise<void>;
}
```

## CopilotEvent

Ver [realtime-events.md](realtime-events.md).

## Tipos referenciados sin definir

Pendientes de especificar: `GenerateRequest`, `LLMEvent`, `AgentCapability`, `AgentRequest`, `AgentEvent`, `Question`, `Suggestion`, `SuggestionDelta`, `AgentTask`, `AgentProgress`, `AgentResult`, `ErrorInfo`.
