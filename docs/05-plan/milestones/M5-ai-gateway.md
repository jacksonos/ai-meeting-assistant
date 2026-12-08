---
id: M5
title: AI Gateway
source: §10
estimate: 4–6 días
status: completed
related:
  [
    ../../01-architecture/cloud-gateway/overview.md,
    ../../02-api/rest.md,
    ../../04-adr/ADR-018-ai-gateway-design.md,
  ]
---

# M5 — AI Gateway

**Estimación:** 4–6 días

> Se ejecuta **antes que M4** ([roadmap](../roadmap.md)). Amplía el gateway mínimo de M3. Diseño en [ADR-018](../../04-adr/ADR-018-ai-gateway-design.md).

## Criterios de aceptación

- [x] API unificada (`/v1/auth/token`, `/v1/sessions`, `/v1/models`, `/v1/transcription/token`, `/v1/usage`).
- [x] Dos proveedores LLM iniciales (`OpenAiLlmProvider` y `AnthropicLlmProvider`, más `FakeLlmProvider`).
- [x] Un proveedor ASR (emisión de tokens y control de consumo).
- [x] Recepción por WebSocket (`/v1/realtime`) de los eventos `transcript.*` enviados por el escritorio (`GatewayRealtimeClient`).
- [x] Model routing por perfiles (`ultra_fast`, `balanced`, `advanced`, `custom`) con fallback automático.
- [x] Gestión de credenciales (`EnvCredentialStore` con `toJSON()` redactado).
- [x] Control de consumo (`UsageService` por sujeto: tokens ASR, tokens LLM entrada/salida y coste estimado).
- [x] Observabilidad de latencia (`LatencyTracker` P50/P95/máx por fase).

## Tareas

| #   | Tarea                                                                                           | Verificación | Estado |
| --- | ----------------------------------------------------------------------------------------------- | ------------ | ------ |
| 1   | ADR-018 y extensión de contratos (`ModelInfo`, `SessionInfo`, `UsageSummary`, `LatencyMetrics`) | L            | ✅     |
| 2   | `EnvCredentialStore`, `LatencyTracker` y `UsageService` (`GET /v1/usage`)                       | L            | ✅     |
| 3   | Adapters SSE `OpenAiLlmProvider`, `AnthropicLlmProvider` y `LlmRouter` (`GET /v1/models`)       | L            | ✅     |
| 4   | `SessionStore` (`/v1/sessions`) y WebSocket `/v1/realtime` (`@fastify/websocket`)               | L            | ✅     |
| 5   | `GatewayRealtimeClient` en `copilot-transcription-core` e integración en `src-tauri`            | L + W        | ✅     |

**Regla:** no avanzar al siguiente milestone si fallan los criterios de aceptación.
