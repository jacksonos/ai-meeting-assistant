---
title: Architecture Decision Records
source: §13
status: reference
---

# ADRs

| ADR                                                 | Decisión                                                                              | Estado       |
| --------------------------------------------------- | ------------------------------------------------------------------------------------- | ------------ |
| [ADR-001](ADR-001-tauri-react.md)                   | Tauri 2 + React                                                                       | proposed     |
| [ADR-002](ADR-002-rust-native-core.md)              | Rust para native core                                                                 | proposed     |
| [ADR-003](ADR-003-wasapi-audio.md)                  | WASAPI para audio                                                                     | proposed     |
| [ADR-004](ADR-004-cloud-transcription.md)           | Cloud transcription                                                                   | proposed     |
| [ADR-005](ADR-005-independent-ai-gateway.md)        | AI Gateway independiente                                                              | proposed     |
| [ADR-006](ADR-006-fast-path-agent-path.md)          | Fast Path / Agent Path                                                                | proposed     |
| [ADR-007](ADR-007-local-agent-bridge.md)            | Agent Bridge local                                                                    | proposed     |
| [ADR-008](ADR-008-sqlite-postgresql.md)             | SQLite + PostgreSQL                                                                   | proposed     |
| [ADR-009](ADR-009-win32-capture-exclusion.md)       | Exclusión Win32 de captura                                                            | proposed     |
| [ADR-010](ADR-010-no-audio-storage.md)              | No almacenar audio por defecto                                                        | proposed     |
| [ADR-011](ADR-011-v1-fast-path-only.md)             | v1 solo Fast Path; Agent Path post-v1 (modifica 006, 007)                             | **accepted** |
| [ADR-012](ADR-012-direct-asr-ephemeral-token.md)    | Audio directo al ASR con token temporal (modifica 004, 005)                           | **accepted** |
| [ADR-013](ADR-013-json-schema-contracts.md)         | JSON Schema como fuente única de contratos                                            | **accepted** |
| [ADR-014](ADR-014-global-hotkeys.md)                | Atajos globales Ctrl+Alt                                                              | **accepted** |
| [ADR-015](ADR-015-audio-engine-design.md)           | Diseño del motor de audio (crate core + `wasapi`, VAD por energía, cola con descarte) | **accepted** |
| [ADR-016](ADR-016-capture-consent-and-echo.md)      | Captura solo tras "Escuchar"; eco con aviso, sin cancelación en v1                    | **accepted** |
| [ADR-017](ADR-017-transcription-engine-design.md)   | Diseño del motor de transcripción (crate core, OpenAI Realtime, gateway mínimo M3)    | **accepted** |
| [ADR-018](ADR-018-ai-gateway-design.md)             | Diseño del AI Gateway unificado (LLM router, sesiones, /v1/realtime, consumo)         | **accepted** |
| [ADR-019](ADR-019-suggestion-and-context-engine.md) | Diseño del Context Engine y Suggestion Engine (detección heurística, 3 alternativas)  | **accepted** |
| [ADR-020](ADR-020-storage-updates-and-release.md)   | Persistencia local SQLite, comprobación de actualizaciones y empaquetado Windows      | **accepted** |
| [ADR-021](ADR-021-gemini-provider-support.md)       | Soporte para Google Gemini (Live API `gemini-4-live` + LLM SSE, modifica 017, 018)    | **accepted** |
| [ADR-022](ADR-022-linux-support.md)                 | Soporte para Linux: PulseAudio/PipeWire, XWayland y atajos de GNOME                   | **accepted** |
| [ADR-023](ADR-023-gnome-capture-exclusion.md)       | Ocultar el overlay al compartir pantalla en GNOME 50, con una extensión opcional      | **accepted** |

## Plantilla

Cada ADR documenta: **Contexto, Decisión, Alternativas consideradas, Consecuencias, Estado**.

Estados válidos: `proposed`, `accepted`, `deprecated`, `superseded`.

Nombre de archivo: `ADR-NNN-slug-en-kebab-case.md`. Un ADR que reemplaza a otro lo indica con `supersedes: ADR-NNN`, y el reemplazado pasa a `superseded`.

> Nota: el original solo da el título y el estado de cada ADR. El contexto, la decisión y las consecuencias se han sacado de las secciones del plan. Las alternativas no están documentadas y quedan como TODO.
