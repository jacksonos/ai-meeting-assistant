---
id: M3
title: Transcription
source: §10
estimate: 3–5 días
status: in-progress
related:
  [
    ../../01-architecture/cloud-gateway/transcription.md,
    ../../04-adr/ADR-017-transcription-engine-design.md,
    ../../06-quality/transcription-tests.md,
  ]
---

# M3 — Transcription

**Estimación:** 3–5 días

> Por [ADR-012](../../04-adr/ADR-012-direct-asr-ephemeral-token.md): el escritorio transcribe con un stream directo al ASR usando un token temporal. Diseño detallado en [ADR-017](../../04-adr/ADR-017-transcription-engine-design.md).

## Criterios de aceptación

Leyenda: [x] verificado · [~] implementado, pendiente de prueba manual con ASR real en Windows · [ ] pendiente. Pruebas manuales: [transcription-tests](../../06-quality/transcription-tests.md).

- [x] Gateway mínimo: autenticación + `POST /v1/transcription/token`.
- [x] Verificado que el proveedor (OpenAI Realtime `gpt-4o-transcribe` / `gpt-4o-mini-transcribe`) admite tokens temporales para streaming desde el cliente (`POST /v1/realtime/client_secrets`).
- [~] Cliente ASR en Rust (`copilot-transcription-core` + `src-tauri/src/transcription/`), un stream por canal.
- [~] Transcripción incremental.
- [~] Español e inglés.
- [~] Dos fuentes identificables.
- [~] Manejo de eventos parciales y finales.
- [~] Recuperación de conexión.
- [~] Contexto técnico configurable.

## Tareas

L = test en Linux/Node, W = CI Windows, M = manual. Estado: ✅ = implementada.

| #   | Tarea                                                                                          | Verificación | Estado                                    |
| --- | ---------------------------------------------------------------------------------------------- | ------------ | ----------------------------------------- |
| 1   | ADR-017 y verificación de tokens temporales de OpenAI Realtime                                 | —            | ✅                                        |
| 2   | Contratos JSON Schema (`TranscriptionTokenRequest`, `TranscriptionTokenResponse`, idioma)      | L            | ✅                                        |
| 3   | Gateway mínimo: auth HMAC (`POST /v1/auth/token`), rate limit y `POST /v1/transcription/token` | L            | ✅                                        |
| 4   | Crate `copilot-transcription-core`: batcher, normalizer, gateway client, adapter OpenAI, motor | L            | ✅                                        |
| 5   | Integración Tauri: `TranscriptionController`, comandos y eventos `transcription://*`           | W + M        | ✅ (CI Windows) · pendiente prueba manual |
| 6   | UI del overlay: vista en vivo, actualización por `id`, idioma y vocabulario técnico            | L            | ✅                                        |
| 7   | Guía de pruebas manuales (`docs/06-quality/transcription-tests.md`)                            | M            | ✅                                        |

## Prueba

Reunión simulada con dos personas hablando, interrupciones, términos técnicos y cambios entre español e inglés ([transcription-tests](../../06-quality/transcription-tests.md)).

**Regla:** no avanzar al siguiente milestone si fallan los criterios de aceptación.
