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

- Prototipo: evaluar **OpenAI Realtime Transcription** con `gpt-live-transcribe` (transcripción incremental y streaming).
- El proveedor debe permanecer **intercambiable**: adapter de cliente en `apps/desktop/src-tauri/src/transcription/` y emisor de tokens en `apps/gateway/src/providers/transcription/`.
- Verificar que el proveedor admite tokens temporales para streaming desde el cliente.
- Resultados normalizados a `TranscriptSegment` → ver [contracts](../../02-api/contracts.md#transcriptsegment).

## Reglas

- Eventos parciales y finales actualizan **el mismo segmento** por su `id`. No representarlos como mensajes independientes duplicados.
- Cada segmento identifica su `source` (`system` | `microphone`).
- Idiomas objetivo: español e inglés, con cambios de idioma dentro de la reunión.
- Contexto técnico (vocabulario) configurable.

> Nombre de modelo y precio sin verificar: confirmar antes de implementar.
