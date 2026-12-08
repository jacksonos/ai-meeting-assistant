---
id: M2
title: Audio Engine
source: §10
estimate: 4–6 días
status: in-progress
related: [../../01-architecture/desktop/audio-engine.md, ../poc.md, ../../06-quality/audio-tests.md]
---

# M2 — Audio Engine

**Estimación:** 4–6 días

## Criterios de aceptación

Leyenda: [x] verificado · [~] implementado, pendiente de prueba en Windows · [ ] pendiente. Pruebas manuales: [audio-tests](../../06-quality/audio-tests.md).

- [~] Capturar audio del sistema.
- [~] Capturar micrófono.
- [~] Seleccionar dispositivos.
- [~] Manejar cambios de dispositivo.
- [~] Evitar bloqueos de interfaz.
- [~] Pausar y reanudar.
- [~] Manejar desconexiones.

## Alcance añadido por ADR-015 / ADR-016

Leyenda: [x] verificado · [~] implementado, pendiente de prueba en Windows · [ ] pendiente.

- [~] La captura empieza solo con "Escuchar" y se detiene con "Detener" ([audio-tests](../../06-quality/audio-tests.md)).
- [~] Indicador de actividad por canal (niveles) en el overlay ([audio-tests](../../06-quality/audio-tests.md)).
- [~] `Ctrl+Alt+P` pausa la captura real ([audio-tests](../../06-quality/audio-tests.md)).
- [~] Aviso de eco ("usa auriculares") ([audio-tests](../../06-quality/audio-tests.md)).
- [~] "Modo comunicaciones" de Windows como opción desactivada por defecto ([audio-tests](../../06-quality/audio-tests.md)).

## Tareas

∥ = se puede hacer en paralelo. L = test en Linux, W = CI Windows, M = manual. Estado: ✅ = implementada.

| #    | Tarea                                                                                                      | Depende de | Verificación | Estado                                    |
| ---- | ---------------------------------------------------------------------------------------------------------- | ---------- | ------------ | ----------------------------------------- |
| 1    | Crear el crate `copilot-audio-core`: tipos, traits y módulos vacíos; añadirlo al workspace y a `AGENTS.md` | —          | L            | ✅                                        |
| 2 ∥  | `convert` + `meter`                                                                                        | 1          | L            | ✅                                        |
| 3 ∥  | `resample` + `framer`                                                                                      | 1          | L            | ✅                                        |
| 4 ∥  | `vad` (energía)                                                                                            | 1          | L            | ✅                                        |
| 5 ∥  | `queue` (descarta lo más antiguo)                                                                          | 1          | L            | ✅                                        |
| 6 ∥  | `echo` (EchoDetector)                                                                                      | 1          | L            | ✅                                        |
| 7    | `pipeline`                                                                                                 | 2–5        | L            | ✅                                        |
| 8    | `supervisor` + `engine` + `testing` (estados Idle/Listening/Paused)                                        | 7          | L            | ✅                                        |
| 9 ∥  | Captura WASAPI: listado, hilos de sistema y micrófono, formato, relleno de silencio                        | 1          | W + M        | ✅ (CI Windows) · pendiente prueba manual |
| 10   | Avisos de dispositivo WASAPI → `EngineEvent`                                                               | 8, 9       | W + M        | ✅ (CI Windows) · pendiente prueba manual |
| 11   | Integración con Tauri: `AudioController`, comandos, eventos, `Ctrl+Alt+P`                                  | 8, 9       | W            | ✅ (CI Windows) · pendiente prueba manual |
| 12   | UI: Escuchar/Detener, niveles, selección de dispositivo, estados, aviso de eco                             | 11         | L            | ✅                                        |
| 13 ∥ | Modo comunicaciones (opción, desactivada por defecto)                                                      | 9          | W + M        | ✅ (CI Windows) · pendiente prueba manual |
| 14   | Documentación y `docs/06-quality/audio-tests.md`                                                           | 12         | M            | ✅                                        |

**Regla:** no avanzar al siguiente milestone si falla algún criterio.

## Cómo verificar en Windows

1. `pnpm install && pnpm dev:desktop`.
2. Seguir la checklist de [audio-tests](../../06-quality/audio-tests.md) y rellenar la tabla de resultados.
3. Medir CPU y RAM en idle y en escucha con `apps/desktop/scripts/measure-resources.ps1` y anotarlo en [performance-metrics](../../06-quality/performance-metrics.md).
4. Registrar las limitaciones observadas (sección "Limitaciones conocidas" de audio-tests).

**Regla:** no avanzar al siguiente milestone si falla algún criterio.
