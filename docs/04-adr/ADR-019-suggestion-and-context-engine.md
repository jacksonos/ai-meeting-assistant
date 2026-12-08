---
id: ADR-019
title: Diseño del Context Engine y Suggestion Engine (M4)
status: accepted
date: 2026-12-08
amends: [ADR-006]
resolves: [OI-06]
related:
  [
    ADR-011-v1-fast-path-only.md,
    ADR-012-direct-asr-ephemeral-token.md,
    ADR-018-ai-gateway-design.md,
    ../01-architecture/cloud-gateway/context-engine.md,
    ../01-architecture/cloud-gateway/suggestion-engine.md,
    ../05-plan/milestones/M4-suggestion-engine.md,
    ../08-review/open-issues.md,
  ]
---

# ADR-019: Diseño del Context Engine y Suggestion Engine (M4)

## Estado

accepted (2026-12-08)

## Contexto

M4 completa el Fast Path de v1 ([ADR-011](ADR-011-v1-fast-path-only.md)): detectar preguntas automáticamente desde la transcripción en vivo, construir el contexto de la reunión sin persistir cada token en base de datos, generar **hasta tres alternativas** de respuesta en streaming con personalización de estilo y profundidad, cancelar generaciones obsoletas cuando llega una pregunta nueva o una petición manual (`Ctrl+Alt+Enter`), y resolver [OI-06](../08-review/open-issues.md#oi-06) (fin de turno y presupuesto de latencia).

## Decisión

1. **Fin de turno y detección heurística (< 1 ms, resuelve OI-06):**
   - La detección automática solo se dispara sobre segmentos `transcript.final` del canal remoto (`system`), nunca sobre `partial` ni sobre el micrófono del usuario.
   - `QuestionDetector` aplica reglas heurísticas bilingües ES/EN (signos `?`/`¿`, partículas interrogativas y peticiones directas de acción), filtra ruido corto y deduplica preguntas equivalentes dentro de una ventana de enfriamiento configurable (8 s por defecto).
   - Presupuesto de latencia por fase para cumplir `P95 < 2,5 s`:
     - Detección heurística: `< 1 ms` (objetivo `< 300 ms` cumplido con margen).
     - Construcción de contexto en RAM: `< 5 ms`.
     - Primer token del LLM (`llmTtft`, perfil `ultra_fast` / `balanced`): `< 1,5 s`.
     - Entrega WebSocket + renderizado en overlay: `< 100 ms`.
2. **Context Engine en tres niveles:**
   - **Working Memory:** últimos 20 segmentos (o ~90 s) de `SessionStore`.
   - **Session Memory:** resumen ligero de temas y preguntas recientes de la sesión activa en RAM.
   - **User Knowledge:** `UserKnowledgeStore` en memoria (consultable, editable y eliminable vía `GET/PUT/DELETE /v1/knowledge`, separado del historial de reuniones).
3. **Tres alternativas en streaming y cancelación inmediata:**
   - El prompt instruye al LLM a emitir tres opciones estructuradas con los marcadores `[ALT 1]`, `[ALT 2]` y `[ALT 3]`. Un parser incremental extrae las alternativas a medida que llegan los deltas y emite `suggestion.started` → `suggestion.delta*` → `suggestion.completed`.
   - Solo existe una generación activa por `sessionId`. Una nueva pregunta detectada o una petición manual (`POST /v1/suggestions` / `Ctrl+Alt+Enter`) aborta inmediatamente la anterior (`AbortController` + `LlmRouter::cancel`) y emite `suggestion.cancelled` (añadido a `CopilotEvent` para avanzar [OI-08](../08-review/open-issues.md#oi-08)).
4. **Personalidad, profundidad y canal bidireccional:**
   - Estilos: `technical` | `executive` | `brief` | `explanatory`. Profundidades: `short` | `medium` | `deep`. Configurables vía `PUT /v1/suggestions/preferences` y desde el overlay.
   - El WebSocket `/v1/realtime` pasa a ser bidireccional: el escritorio envía `transcript.*` y recibe `question.detected` y `suggestion.*` en tiempo real.

## Alternativas consideradas

- **Usar un LLM secundario para detectar preguntas:** añadiría 300–800 ms extra y duplicaría el coste, incumpliendo el objetivo `< 300 ms`.

## Consecuencias

- Las preguntas reales sin signo `?` ni palabras clave explícitas pueden requerir el atajo manual `Ctrl+Alt+Enter`.
- En M7 se añadirá persistencia local/SQLite para `UserKnowledge` y preferencias entre reinicios.
