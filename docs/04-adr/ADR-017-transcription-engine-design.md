---
id: ADR-017
title: Diseño del motor de transcripción (M3)
status: accepted
date: 2026-12-08
amends: [ADR-012]
resolves: []
related:
  [
    ADR-010-no-audio-storage.md,
    ADR-012-direct-asr-ephemeral-token.md,
    ADR-013-json-schema-contracts.md,
    ADR-015-audio-engine-design.md,
    ../01-architecture/cloud-gateway/transcription.md,
    ../05-plan/milestones/M3-transcription.md,
    ../08-review/open-issues.md,
  ]
---

# ADR-017: Diseño del motor de transcripción (M3)

## Estado

accepted (2026-12-08)

## Contexto

M3 requiere transcripción en streaming directo desde el escritorio hacia el proveedor ASR usando tokens temporales emitidos por un gateway mínimo ([ADR-012](ADR-012-direct-asr-ephemeral-token.md)), con dos canales independientes (`system` y `microphone`), soporte bilingüe español/inglés con cambios dentro de la misma reunión, vocabulario técnico configurable, actualización incremental de parciales a finales por `id` y recuperación ante caídas de conexión. Además, el entorno de desarrollo es WSL y el crate de Tauri (`copilot-desktop`) solo compila en Windows.

## Decisión

1. **Proveedor ASR verificado (actualiza OI-14 en cuanto al modelo):** OpenAI Realtime Transcription admite tokens efímeros (`client_secrets`) mediante `POST https://api.openai.com/v1/realtime/client_secrets` (`session.type = "transcription"`, que devuelve `{ value, expires_at }`) y streaming directo por WebSocket en `wss://api.openai.com/v1/realtime?intent=transcription` autenticado con `Authorization: Bearer <token>`. Los modelos verificados son `gpt-4o-transcribe` (predeterminado) y `gpt-4o-mini-transcribe` (alternativa de menor coste/latencia, configurable vía `OPENAI_TRANSCRIPTION_MODEL`). El nombre preliminar `gpt-live-transcribe` queda reemplazado.
2. **Formato de audio y agrupación en lotes:** `audio/pcm` a `24000` Hz mono PCM16 LE, coincidente con el `OutputFormat` predeterminado de `copilot-audio-core` (frames de 20 ms). Los frames se agrupan en lotes de 100 ms (5 frames = 4800 bytes) y se envían en base64 con `input_audio_buffer.append`. La detección de turno en servidor (`server_vad`) segmenta el habla y emite `conversation.item.input_audio_transcription.delta` y `.completed`.
3. **Bilingüe ES/EN y contexto técnico:** Modo de idioma `auto` (predeterminado; omite `language` en la sesión para que OpenAI detecte español e inglés por turno) | `es` | `en`. El vocabulario técnico opcional (`prompt`, ≤ 1000 caracteres) se pasa en la configuración de la sesión.
4. **Separación en crate puro Rust:** Se crea `copilot-transcription-core` (`apps/desktop/crates/transcription-core`), compilable y verificable en Linux y Windows, con los traits (`TokenClient`, `AsrAdapter`, `AsrAudioSink`, `AsrEventStream`), `SegmentNormalizer`, `AudioBatcher`, `OpenAiRealtimeAdapter` (`tokio-tungstenite` + `rustls`), `GatewayTokenClient` (`reqwest` + `rustls`), `TranscriptionEngine` (workers asíncronos por canal con reconexión exponencial) y dobles de prueba bajo la feature `testing`. La integración con Tauri vive en `apps/desktop/src-tauri/src/transcription/`.
5. **Gateway mínimo en M3:** Autenticación con tokens Bearer HMAC-SHA256 de corta duración (`POST /v1/auth/token`), endpoint protegido `POST /v1/transcription/token` con limitación de tasa en memoria y `TranscriptionTokenProvider` intercambiable (`openai` y `fake`). No se registran en logs tokens, cabeceras de autorización ni contenido de la reunión.
6. **Sin persistencia de audio ni transcripciones:** Todo el estado de transcripción se mantiene en memoria durante la sesión activa ([ADR-010](ADR-010-no-audio-storage.md), [security-privacy](../03-security/security-privacy.md)).

## Alternativas consideradas

- **Mantener todo el cliente ASR dentro de `src-tauri`:** impediría ejecutar las pruebas unitarias y de protocolo WebSocket en Linux/WSL.
- **Usar WebRTC en lugar de WebSocket:** añade complejidad innecesaria en Rust nativo cuando ya capturamos PCM16 24 kHz en `copilot-audio-core`.

## Consecuencias

- Toda la lógica de normalización, agrupación de audio, cliente de gateway, protocolo WebSocket de OpenAI y máquina de estados/reconexión se prueba en Linux sin dispositivos reales ni claves en el cliente.
- **Limitaciones conocidas:** los precios de `gpt-4o-transcribe` / `gpt-4o-mini-transcribe` deben verificarse frente a la tarifa vigente de OpenAI antes del lanzamiento; transcribir `system` y `microphone` a la vez duplica los minutos facturados cuando ambos canales están activos; durante una caída de red, el audio capturado se descarta en lugar de acumular habla atrasada para no disparar la latencia al reconectar.
