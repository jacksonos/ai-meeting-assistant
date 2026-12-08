---
id: ADR-004
title: Transcripción en cloud
status: proposed
source: §13 (título); contenido derivado de las secciones indicadas en "Contexto"
related: [../01-architecture/cloud-gateway/transcription.md, ../06-quality/costs.md]
---

# ADR-004: Transcripción en cloud

## Estado

proposed. La ruta del audio la fija [ADR-012](ADR-012-direct-asr-ephemeral-token.md): directo al proveedor con token temporal.

## Contexto

Se necesita transcripción incremental en español e inglés con baja latencia, sin cargar la PC del usuario (§1, §4.3).

## Decisión

Transcribir mediante un proveedor ASR cloud en streaming, detrás de un adapter intercambiable. Primer candidato a evaluar: OpenAI Realtime Transcription (`gpt-live-transcribe`).

## Alternativas consideradas

_No documentadas en el plan original. TODO: completar antes de pasar a `accepted`._

## Consecuencias

- Coste por minuto de audio (ver costs.md).
- El audio sale del dispositivo: implica TLS y políticas de retención del proveedor.
- Nombre de modelo y precio pendientes de verificar.
