---
id: ADR-012
title: Audio directo al proveedor ASR con token temporal
status: accepted
date: 2026-12-08
amends: [ADR-004, ADR-005]
resolves: [OI-04, OI-05]
related:
  [
    ADR-004-cloud-transcription.md,
    ADR-005-independent-ai-gateway.md,
    ../01-architecture/cloud-gateway/transcription.md,
    ../02-api/rest.md,
  ]
---

# ADR-012: Audio directo al proveedor ASR con token temporal

## Estado

accepted (2026-12-08)

## Contexto

- Enviar el audio escritorio → gateway → ASR añade un salto de red, latencia y ancho de banda en el servidor (OI-05).
- Con esa ruta, M3 (transcripción) depende del gateway, que llega en M5 (OI-04).
- Las API keys del proveedor no deben vivir en el escritorio.

## Decisión

1. El escritorio pide al gateway un **token temporal y de alcance limitado** para el proveedor ASR (`POST /v1/transcription/token`).
2. El escritorio abre la conexión de streaming **directamente con el proveedor ASR**, una por canal (`system`, `microphone`).
3. El escritorio normaliza los resultados a `TranscriptSegment` y envía al gateway, por WebSocket, **solo texto** (`transcript.delta` / `transcript.final`) para el Context Engine y el Suggestion Engine.
4. El gateway sigue guardando las credenciales, controlando el consumo y sirviendo los LLM.

**Requisito previo:** verificar que el proveedor elegido admite tokens temporales para streaming desde el cliente. Si no los admite, se vuelve a la ruta por el gateway solo para ese proveedor, detrás del mismo adapter.

## Alternativas consideradas

1. **Audio a través del gateway (plan original):** control centralizado, pero más latencia y coste de servidor, y obliga a adelantar el gateway completo.

## Consecuencias

- Menos latencia y menos coste de servidor; el audio no pasa por nuestra infraestructura.
- El adapter de transcripción vive en el **escritorio** (Rust), no en `apps/gateway/providers/transcription`.
- M3 solo necesita un gateway mínimo: autenticación + endpoint de token.
- El consumo de ASR se registra al emitir el token o a partir de los eventos que reporta el escritorio, no midiendo el audio en el servidor.
