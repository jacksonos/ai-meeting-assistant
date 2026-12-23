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

> En Linux, el backend usa la API de PulseAudio (también sobre PipeWire): ver [ADR-022](../../04-adr/ADR-022-linux-support.md). El resto del motor es común.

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

## Diseño de implementación (M2)

Decisiones: [ADR-015](../../04-adr/ADR-015-audio-engine-design.md) (diseño) y [ADR-016](../../04-adr/ADR-016-capture-consent-and-echo.md) (captura solo tras "Escuchar", eco con aviso).

### Estructura

```text
apps/desktop/crates/audio-core/            crate `copilot-audio-core`: puro Rust, se prueba en Linux
  src/lib.rs        Channel{System, Microphone}, AudioError, OutputFormat{sample_rate: 24_000, frame_ms: 20}
  src/frame.rs      AudioFrame{channel, seq: u64, captured_at_ns: u64, sample_rate: u32,
                               samples: Box<[i16]>, speech: bool, discontinuity: bool}
  src/convert.rs    InputFormat{sample_rate, channels, kind: SampleKind}; decode_to_f32; downmix
  src/resample.rs   rubato (FFT, síncrono); se omite si la frecuencia ya coincide
  src/framer.rs     frames de 20 ms exactos; el resto pasa al siguiente frame
  src/vad.rs        trait Vad { fn process(&mut self, &[i16]) -> bool; fn reset(&mut self) }; EnergyVad
  src/meter.rs      ChannelMeter (atómicos: rms_db, peak, speech, drops)
  src/echo.rs       EchoDetector (correlación de envolventes entre canales)
  src/queue.rs      frame_queue(cap) -> (FrameSender, FrameReceiver); descarta lo más antiguo
  src/pipeline.rs   ChannelPipeline::{new, push(&[u8], captured_at_ns), push_silence(frames), reset}
  src/backend.rs    trait CaptureBackend: Send { list_devices; open(...) -> Box<dyn CaptureStream>; watch(...) }
                    trait CaptureStream: Send { start; stop; device }
  src/supervisor.rs reducer puro: fn step(&mut State, EngineEvent, now) -> Vec<Action>
  src/engine.rs     AudioEngine::{new(backend, cfg), start_listening, stop_listening, set_paused,
                                  set_channel_enabled, select_device, subscribe(Channel), status}
  src/testing.rs    (feature "testing") FakeBackend, SyntheticSource
apps/desktop/src-tauri/src/audio/
  mod.rs            AudioController (estado gestionado), comandos y eventos IPC
  wasapi/           #[cfg(windows)]: capture.rs, devices.rs, format.rs
```

### Estados del motor

```text
Idle ──Escuchar──► Listening ◄──Ctrl+Alt+P──► Paused
  ▲                    │
  └──────Detener───────┘
```

Cada canal tiene además su propio estado: `Disabled`, `Starting`, `Capturing`, `Reconnecting{attempt}` o `Error`, junto con el dispositivo activo y si es un dispositivo de respaldo.

### IPC con la UI

- **Comandos:** `get_audio_status`, `list_audio_devices` (async), `start_listening`, `stop_listening`, `set_audio_paused`, `set_channel_enabled`, `set_audio_device`.
- **Eventos:** `audio://status` (solo cuando hay cambios) y `audio://levels` (15 Hz: rms y pico por canal, voz, descartes, `echoSuspected`).

### Pruebas

| Qué                                                                | Dónde                                     |
| ------------------------------------------------------------------ | ----------------------------------------- |
| DSP, cola, supervisor, motor con `FakeBackend` y `SyntheticSource` | Linux: `cargo test -p copilot-audio-core` |
| UI con bridge falso                                                | Linux: Vitest                             |
| Compilación, clippy, helpers puros de WASAPI                       | CI `windows-latest`                       |
| Dispositivos reales, Bluetooth, eco, CPU                           | Manual: `docs/06-quality/audio-tests.md`  |

- En builds de depuración, `COPILOT_AUDIO_BACKEND=synthetic` arranca la app sin dispositivos.
- Ningún test escribe ni versiona audio (ADR-010).

### Notas de implementación

- **Reinicio de streams:** los streams WASAPI no se pueden reiniciar. Pausar/reanudar y los cambios de dispositivo cierran y reabren el stream. El pipeline se reutiliza con `reset`; `seq` continúa y el primer frame tras reabrir lleva `discontinuity`.
- **Marca de tiempo:** el reloj del pipeline se ancla al QPC de los paquetes; el silencio avanza el reloj para que `captured_at_ns` siga la pared.
- **Reconexión:** el backoff se reinicia tras 5 s estables. Los errores de streams antiguos se ignoran mediante una generación por stream.
- **Modo comunicaciones:** bandera compartida leída al abrir el micrófono. Cambiarla durante la escucha reabre solo el micrófono.
- **Feature `synthetic-audio`:** no está activa por defecto; `pnpm dev:desktop` la activa. `COPILOT_AUDIO_BACKEND=synthetic` solo tiene efecto en builds de depuración con esa feature.
- **Contrato IPC:** la fuente de verdad son los comentarios de cabecera de `apps/desktop/src-tauri/src/audio/controller.rs` (comandos, argumentos y eventos). La lista de arriba es un resumen.
