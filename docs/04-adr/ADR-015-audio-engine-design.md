---
id: ADR-015
title: Diseño del motor de audio (M2)
status: accepted
date: 2026-12-08
amends: [ADR-003]
resolves: []
related:
  [
    ADR-003-wasapi-audio.md,
    ADR-010-no-audio-storage.md,
    ADR-016-capture-consent-and-echo.md,
    ../01-architecture/desktop/audio-engine.md,
    ../05-plan/milestones/M2-audio-engine.md,
  ]
---

# ADR-015: Diseño del motor de audio (M2)

## Estado

accepted (2026-12-08)

## Contexto

M2 tiene que capturar el audio del sistema y el micrófono en Windows, normalizarlo para la transcripción (M3), detectar voz y sobrevivir a cambios de dispositivo. La máquina de desarrollo es WSL: el crate de Tauri solo compila en Windows.

## Decisión

1. **Separación de crates:** toda la lógica independiente de la plataforma va en el crate `copilot-audio-core` (`apps/desktop/crates/audio-core`), que compila y se prueba en Linux: conversión, remuestreo, troceado en frames, VAD, medidores, cola, supervisor y motor con un backend falso. El código WASAPI vive bajo `cfg(windows)` en `src-tauri/src/audio/`.
2. **Acceso a WASAPI:** crate `wasapi` 0.28. Incluye captura del audio del sistema (loopback), modo por eventos, avisos de dispositivo (`DeviceEventCallbacks`, que envuelve IMMNotificationClient) y eventos de desconexión de sesión. Depende de `windows` 0.62; cualquier interop COM propia usa esa misma versión.
3. **Hilos:**
   - un hilo de captura por canal, con COM MTA, por eventos y periodo de ~10 ms; procesa el audio en el mismo hilo (<1 ms por periodo);
   - un hilo supervisor con una máquina de estados pura: comandos, eventos de dispositivo, reconexión y eventos a la UI;
   - los niveles se publican en atómicos; la UI recibe `audio://levels` a 15 Hz y `audio://status` solo cuando hay cambios.
4. **Entrega a consumidores (M3):** una cola acotada por canal (~2 s) con política de **descartar lo más antiguo** y un contador de descartes. Nunca bloquea al hilo de captura: el audio atrasado no sirve para transcribir en streaming.
5. **Formato:** decodificar → f32 → mezcla a mono → remuestreo con `rubato` (FFT, síncrono; se omite si la frecuencia ya coincide) → frames de 20 ms → PCM16 con saturación. Salida de referencia: 24 kHz mono, configurable por proveedor.
6. **VAD:** propio, basado en energía, detrás de `trait Vad`: suelo de ruido adaptativo, umbral de +9 dB (mínimo −50 dBFS) y 300 ms de margen tras la voz. Solo marca `AudioFrame::speech`; no descarta audio. Si hace falta más precisión, se cambiará por `earshot`.
7. **Pausa:** un `AtomicBool` por canal que se comprueba antes de copiar audio, más `IAudioClient::Stop()`, que también apaga el indicador de micrófono de Windows. Al reanudar, el primer frame lleva `discontinuity = true`.
8. **Dispositivos:** `DeviceSelection = Default | Specific(id)`.
   - `Default` sigue al dispositivo predeterminado, con 300 ms de espera para agrupar ráfagas de eventos.
   - Si un dispositivo `Specific` se desconecta (p. ej. Bluetooth), el canal pasa temporalmente al predeterminado y vuelve al elegido cuando reaparece.
   - Ante errores del stream, reconexión con esperas de 0,2 / 0,5 / 1 / 2 / 5 s.
   - Si un dispositivo no entrega paquetes durante el silencio, se rellena con silencio según el tiempo transcurrido.
   - La selección se guarda solo en memoria hasta M7.

## Alternativas consideradas

- **`cpal` 0.18:** no avisa cuando se añaden o quitan dispositivos, y su API de loopback está cambiando.
- **`windows-sys` directo:** habría que escribir a mano las vtables COM de IMMNotificationClient.
- **Conversión automática de WASAPI (`AUTOCONVERTPCM`):** no se puede probar en Linux y su calidad no es controlable.
- **`webrtc-vad`:** sin mantenimiento desde 2019 y necesita compilar C.
- **Silero/ONNX:** necesita el runtime de ONNX, aumenta el binario y complica la compilación.
- **Cola que bloquea o crece sin límite:** pone en riesgo la latencia y la memoria.

## Consecuencias

- Casi toda la lógica de audio se prueba en Linux con fuentes sintéticas generadas en los tests, sin archivos de audio (ADR-010).
- En el crate de escritorio conviven `windows` 0.62 (a través de `wasapi`) y `windows-sys` 0.101: compila más lento en Windows.
- Los runners de la CI probablemente no tienen dispositivos de audio: las pruebas con dispositivos reales son manuales o `#[ignore]`.
