---
id: ADR-003
title: WASAPI para la captura de audio
status: proposed
source: §13 (título); contenido derivado de las secciones indicadas en "Contexto"
related: [../01-architecture/desktop/audio-engine.md, ../05-plan/milestones/M2-audio-engine.md]
---

# ADR-003: WASAPI para la captura de audio

## Estado

proposed. El diseño detallado y las alternativas están en [ADR-015](ADR-015-audio-engine-design.md).

## Contexto

Hay que capturar a la vez el audio del sistema (la reunión) y el micrófono, manteniendo los canales separados (§4.2).

## Decisión

Usar WASAPI Loopback para el audio del sistema y WASAPI Capture para el micrófono, desde Rust. Normalizar a PCM16 y aplicar VAD localmente.

## Alternativas consideradas

_No documentadas en el plan original. TODO: completar antes de pasar a `accepted`._

## Consecuencias

- Canales separados: atribución de hablante y activación independiente.
- Hay que gestionar cambios de dispositivo, Bluetooth y dispositivo predeterminado.
- Dos flujos de transcripción pueden duplicar el coste (§12).
