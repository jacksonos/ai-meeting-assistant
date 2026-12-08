---
title: Audio Engine
source: §4.2
status: proposed
related:
  [
    ../../04-adr/ADR-003-wasapi-audio.md,
    ../cloud-gateway/transcription.md,
    ../../05-plan/milestones/M2-audio-engine.md,
  ]
---

# Audio Engine

WASAPI desde Rust, con dos fuentes independientes:

1. **System Audio — WASAPI Loopback:** audio reproducido por el dispositivo de salida (la reunión).
2. **Microphone — WASAPI Capture:** voz del usuario.

**Los dos canales permanecen separados hasta la transcripción.** Motivos:

- Diferenciar la voz del usuario de la de participantes remotos.
- Evitar duplicación accidental de audio.
- Facilitar speaker attribution y análisis de turnos.
- Activar/desactivar cada canal de forma independiente.

## Pipeline

```text
System Audio (WASAPI Loopback) ─┐
                                ├─> Audio Normalizer
Microphone (WASAPI Capture) ────┘
                                      |
                                      v
                                VAD / Buffer
                                      |
                                      v
                  Streams directos al ASR (uno por canal)
                  con token temporal del gateway (ADR-012)
```

## Requisitos técnicos

- PCM16 como formato normalizado de transporte.
- Resampling y conversión de canales según el proveedor ASR.
- 24 kHz mono como formato de referencia cuando el proveedor lo requiera.
- Buffers de corta duración.
- VAD local.
- Backpressure para evitar acumulación de audio.
- Reconexión automática.
- Selección y cambio de dispositivos.
- Manejo de desconexiones Bluetooth y de cambios del dispositivo predeterminado.
- Pausa y reanudación inmediata.

**Restricción:** no grabar la reunión completa en un archivo local como requisito del pipeline.

> Ver problemas abiertos: [eco/AEC (OI-02)](../../08-review/open-issues.md#oi-02) y [canales mezclados en el diagrama (OI-11)](../../08-review/open-issues.md#oi-11).
