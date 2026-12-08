---
id: ADR-018
title: Diseño del AI Gateway unificado (M5)
status: accepted
date: 2026-12-08
amends: [ADR-005]
resolves: []
related:
  [
    ADR-005-independent-ai-gateway.md,
    ADR-010-no-audio-storage.md,
    ADR-012-direct-asr-ephemeral-token.md,
    ADR-013-json-schema-contracts.md,
    ../01-architecture/cloud-gateway/overview.md,
    ../02-api/rest.md,
    ../02-api/realtime-events.md,
    ../05-plan/milestones/M5-ai-gateway.md,
  ]
---

# ADR-018: Diseño del AI Gateway unificado (M5)

## Estado

accepted (2026-12-08)

## Contexto

M5 amplía el gateway mínimo de M3 para convertirse en el AI Gateway completo (ejecutado antes que M4 según el [roadmap](../05-plan/roadmap.md)): API REST (`/v1/sessions`, `/v1/models`, `/v1/transcription/token`, `/v1/usage`), canal WebSocket `/v1/realtime` para recibir `transcript.delta` / `transcript.final` desde el escritorio ([ADR-012](ADR-012-direct-asr-ephemeral-token.md)), dos proveedores LLM iniciales (OpenAI y Anthropic) detrás del contrato `LLMProvider`, perfiles de enrutamiento con fallback (`ultra_fast`, `balanced`, `advanced`, `custom`), gestión centralizada de credenciales, control de consumo y observabilidad de latencia por fase.

## Decisión

1. **Adapters SSE nativos sobre `fetch` para OpenAI y Anthropic:** sin SDKs pesados acoplados; ambos implementan `LLMProvider` (`generate` + `cancel`), soportan cancelación inmediata con `AbortController`, miden el tiempo al primer token (TTFT) y permiten inyectar `fetch` en pruebas unitarias. Se incluye `FakeLlmProvider` para desarrollo local y tests.
2. **`LlmRouter` basado en perfiles:** asigna los perfiles `ultra_fast`, `balanced`, `advanced` y `custom` a pares proveedor+modelo configurables por variables de entorno (nunca acoplados al dominio), con fallback automático al proveedor secundario configurado si el primario no tiene credenciales o falla antes del primer token con un error reintentable.
3. **`CredentialStore` centralizado:** encapsula las claves de proveedores (`openai`, `anthropic`, `gatewayApiKey`) en un almacén con `toJSON()` redactado (solo expone disponibilidad booleana, nunca secretos en claro).
4. **Estado en memoria (`SessionStore`, `UsageService`, `LatencyTracker`):** el contexto activo de la reunión vive en RAM del gateway ([overview](../01-architecture/cloud-gateway/overview.md), [data-model](../01-architecture/data-model.md)) y se limpia al finalizar la sesión (`POST /v1/sessions/:id/finish`). El consumo registra tokens ASR emitidos, tokens de entrada/salida LLM, coste estimado y latencias P50/P95/máx por fase (`transcriptionToken`, `wsIngest`, `llmTtft`, `llmTotal`).
5. **WebSocket `/v1/realtime` (`@fastify/websocket`):** autenticado mediante `Authorization: Bearer <token>` o `?token=<token>`, valida eventos `CopilotEvent` (`transcript.delta` / `transcript.final`), actualiza los segmentos en memoria por `id` sin duplicados y notifica a listeners internos listos para M4 (Context & Suggestion Engine).
6. **Envío de texto desde el escritorio (`GatewayRealtimeClient`):** `copilot-transcription-core` reenvía los `TranscriptSegment` emitidos hacia `ws(s)://<gateway>/v1/realtime` como `CopilotEvent` sin bloquear la transcripción ni la UI si el gateway no está disponible.

## Alternativas consideradas

- **Usar SDKs oficiales de OpenAI y Anthropic:** aumentan el tamaño de dependencias y dificultan las pruebas deterministas de streaming SSE y cancelación sin red.
- **Persistir cada segmento en PostgreSQL en M5:** descartado por latencia y por la regla de mantener el contexto activo en memoria hasta el cierre/retención opcional.

## Consecuencias

- El gateway queda listo para que M4 conecte el Context Engine y el Suggestion Engine sobre `SessionStore`, `LlmRouter` y el stream `/v1/realtime`.
- El coste estimado por modelo utiliza una tabla configurable en memoria que deberá actualizarse antes de producción comercial.
