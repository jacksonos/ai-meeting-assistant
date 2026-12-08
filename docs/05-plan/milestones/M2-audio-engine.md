---
id: M2
title: Audio Engine
source: §10
estimate: 4–6 días
status: in-progress
related: [../../01-architecture/desktop/audio-engine.md, ../poc.md]
---

# M2 — Audio Engine

**Estimación:** 4–6 días

## Criterios de aceptación

- [ ] Capturar audio del sistema.
- [ ] Capturar micrófono.
- [ ] Seleccionar dispositivos.
- [ ] Manejar cambios de dispositivo.
- [ ] Evitar bloqueos de interfaz.
- [ ] Pausar y reanudar.
- [ ] Manejar desconexiones.

## Alcance añadido por ADR-015 / ADR-016

- [ ] La captura empieza solo con "Escuchar" y se detiene con "Detener".
- [ ] Indicador de actividad por canal (niveles) en el overlay.
- [ ] `Ctrl+Alt+P` pausa la captura real.
- [ ] Aviso de eco ("usa auriculares").
- [ ] "Modo comunicaciones" de Windows como opción desactivada por defecto.

## Tareas

∥ = se puede hacer en paralelo. L = test en Linux, W = CI Windows, M = manual.

| #    | Tarea                                                                                                      | Depende de | Verificación |
| ---- | ---------------------------------------------------------------------------------------------------------- | ---------- | ------------ |
| 1    | Crear el crate `copilot-audio-core`: tipos, traits y módulos vacíos; añadirlo al workspace y a `AGENTS.md` | —          | L            |
| 2 ∥  | `convert` + `meter`                                                                                        | 1          | L            |
| 3 ∥  | `resample` + `framer`                                                                                      | 1          | L            |
| 4 ∥  | `vad` (energía)                                                                                            | 1          | L            |
| 5 ∥  | `queue` (descarta lo más antiguo)                                                                          | 1          | L            |
| 6 ∥  | `echo` (EchoDetector)                                                                                      | 1          | L            |
| 7    | `pipeline`                                                                                                 | 2–5        | L            |
| 8    | `supervisor` + `engine` + `testing` (estados Idle/Listening/Paused)                                        | 7          | L            |
| 9 ∥  | Captura WASAPI: listado, hilos de sistema y micrófono, formato, relleno de silencio                        | 1          | W + M        |
| 10   | Avisos de dispositivo WASAPI → `EngineEvent`                                                               | 8, 9       | W + M        |
| 11   | Integración con Tauri: `AudioController`, comandos, eventos, `Ctrl+Alt+P`                                  | 8, 9       | W            |
| 12   | UI: Escuchar/Detener, niveles, selección de dispositivo, estados, aviso de eco                             | 11         | L            |
| 13 ∥ | Modo comunicaciones (opción, desactivada por defecto)                                                      | 9          | W + M        |
| 14   | Documentación y `docs/06-quality/audio-tests.md`                                                           | 12         | M            |

**Regla:** no avanzar al siguiente milestone si falla algún criterio.
