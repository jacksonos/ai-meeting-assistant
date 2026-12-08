---
title: Transcription Engine
source: §4.3
status: proposed
related:
  [
    ../desktop/audio-engine.md,
    ../../02-api/contracts.md,
    ../../04-adr/ADR-004-cloud-transcription.md,
    ../../06-quality/costs.md,
  ]
---

# Transcription Engine

> **Ruta del audio ([ADR-012](../../04-adr/ADR-012-direct-asr-ephemeral-token.md)):** el escritorio pide un token temporal (`POST /v1/transcription/token`) y abre un stream directo con el proveedor por canal. El adapter ASR vive en el escritorio (Rust); el gateway solo emite tokens, controla el consumo y recibe el texto.

- Prototipo: **OpenAI Realtime Transcription** con `gpt-4o-transcribe` (predeterminado) o `gpt-4o-mini-transcribe` ([ADR-017](../../04-adr/ADR-017-transcription-engine-design.md)), que reemplazan al nombre preliminar `gpt-live-transcribe`.
- El proveedor debe permanecer **intercambiable**: adapter de cliente en `apps/desktop/crates/transcription-core` (conectado desde `apps/desktop/src-tauri/src/transcription/`) y emisor de tokens en `apps/gateway/src/providers/transcription/`.
- Verificado que OpenAI Realtime admite tokens temporales (`POST /v1/realtime/client_secrets` con `session.type = "transcription"`) para streaming directo desde el cliente por WebSocket (`wss://api.openai.com/v1/realtime?intent=transcription`).
- Resultados normalizados a `TranscriptSegment` → ver [contracts](../../02-api/contracts.md#transcriptsegment).

## Reglas

- Eventos parciales y finales actualizan **el mismo segmento** por su `id`. No representarlos como mensajes independientes duplicados.
- Cada segmento identifica su `source` (`system` | `microphone`).
- Idiomas objetivo: español e inglés, con cambios de idioma dentro de la reunión.
- Contexto técnico (vocabulario) configurable.

> Precio vigente de los modelos OpenAI Realtime Transcription: verificar antes del lanzamiento comercial.
