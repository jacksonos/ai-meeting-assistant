---
id: M4
title: Suggestion Engine
source: §10
estimate: 4–6 días
status: completed
related:
  [
    ../../01-architecture/cloud-gateway/suggestion-engine.md,
    ../../01-architecture/cloud-gateway/context-engine.md,
    ../../04-adr/ADR-019-suggestion-and-context-engine.md,
  ]
---

# M4 — Suggestion Engine

**Estimación:** 4–6 días

Diseño en [ADR-019](../../04-adr/ADR-019-suggestion-and-context-engine.md).

## Criterios de aceptación

- [x] Detección automática de preguntas (`QuestionDetector`, heurístico bilingüe ES/EN `< 1 ms` sobre `transcript.final` de `system` con deduplicación).
- [x] Respuestas contextuales (`ContextBuilder` con Working Memory, Session Memory y `UserKnowledgeStore` en `GET/PUT/DELETE /v1/knowledge`).
- [x] Tres alternativas (`parseAlternatives` sobre marcadores `[ALT 1]` / `[ALT 2]` / `[ALT 3]` + selector `1/2/3` en overlay).
- [x] Streaming de texto (`suggestion.started` → `suggestion.delta*` → `suggestion.completed` vía `/v1/realtime` hacia `Overlay`).
- [x] Cancelación de respuestas anteriores (`AbortController` + `LlmRouter::cancel` + evento `suggestion.cancelled` al llegar nueva pregunta o pulsar Cancelar).
- [x] Configuración de personalidad y profundidad (`PUT /v1/suggestions/preferences`, `SuggestionStyle`, `SuggestionDepth` y `ModelProfile`).

## Tareas

| #   | Tarea                                                                                         | Verificación | Estado |
| --- | --------------------------------------------------------------------------------------------- | ------------ | ------ |
| 1   | ADR-019 y contratos (`Question`, `Suggestion*`, `CopilotEvent` en `packages/contracts`)       | L            | ✅     |
| 2   | `UserKnowledgeStore`, `ContextBuilder`, `QuestionDetector`, `SuggestionService` y `/realtime` | L            | ✅     |
| 3   | `GatewayRealtimeClient` bidireccional y `SuggestionController` en `src-tauri`                 | L + W        | ✅     |
| 4   | Overlay UI: barra compacta, 3 alternativas, cancelar y selector de personalidad/profundidad   | L            | ✅     |

**Regla:** no avanzar al siguiente milestone si fallan los criterios de aceptación.
