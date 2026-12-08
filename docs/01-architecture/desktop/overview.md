---
title: Aplicación de escritorio — estructura
source: §4.1
status: proposed
related: [audio-engine.md, overlay-windows.md, ../repo-structure.md]
---

# Aplicación de escritorio

Módulos independientes:

| Módulo                                                                             | Responsabilidad                                                                                                                              | Doc                                                                    |
| ---------------------------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------- | ---------------------------------------------------------------------- |
| Overlay UI                                                                         | Estado, transcripciones y sugerencias                                                                                                        | [overlay-windows.md](overlay-windows.md)                               |
| Window Manager                                                                     | Transparencia, always-on-top, exclusión de capturas, estados de ventana                                                                      | [overlay-windows.md](overlay-windows.md)                               |
| Audio Engine                                                                       | Captura, normalización, VAD, buffering                                                                                                       | [audio-engine.md](audio-engine.md)                                     |
| Transcription Client                                                               | Streaming directo al ASR con token temporal; normaliza a `TranscriptSegment` ([ADR-012](../../04-adr/ADR-012-direct-asr-ephemeral-token.md)) | [../cloud-gateway/transcription.md](../cloud-gateway/transcription.md) |
| Session Manager                                                                    | Ciclo de vida de reuniones y estado                                                                                                          | —                                                                      |
| Local Agent Bridge (post-v1, [ADR-011](../../04-adr/ADR-011-v1-fast-path-only.md)) | Comunicación con agentes locales                                                                                                             | [../cloud-gateway/agents.md](../cloud-gateway/agents.md)               |
| Settings                                                                           | Preferencias, modelos, dispositivos, privacidad                                                                                              | —                                                                      |

Persistencia local: SQLite (configuración y estado). Secretos: Windows Credential Manager.
