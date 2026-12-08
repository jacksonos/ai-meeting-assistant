---
id: M3
title: Transcription
source: §10
estimate: 3–5 días
status: pending
related: [../../01-architecture/cloud-gateway/transcription.md]
---

# M3 — Transcription

**Estimación:** 3–5 días

> Por [ADR-012](../../04-adr/ADR-012-direct-asr-ephemeral-token.md): el escritorio transcribe con un stream directo al ASR usando un token temporal.

## Criterios de aceptación

- [ ] Gateway mínimo: autenticación + `POST /v1/transcription/token`.
- [ ] Verificado que el proveedor admite tokens temporales para streaming desde el cliente.
- [ ] Cliente ASR en Rust (`src-tauri/src/transcription/`), un stream por canal.

- [ ] Transcripción incremental.
- [ ] Español e inglés.
- [ ] Dos fuentes identificables.
- [ ] Manejo de eventos parciales y finales.
- [ ] Recuperación de conexión.
- [ ] Contexto técnico configurable.

## Prueba

Reunión simulada con dos personas hablando, interrupciones, términos técnicos y cambios entre español e inglés.

**Regla:** no avanzar al siguiente milestone si falla algún criterio.
