---
title: Problemas abiertos (revisión del plan)
source: revisión crítica del plan v1.0, 2026-12-08
status: open
note: Son hallazgos y propuestas, NO decisiones. Resolver cada uno con un ADR o un cambio de plan.
---

# Problemas abiertos

| ID    | Severidad                                                                                | Tema                                                       | Afecta                     |
| ----- | ---------------------------------------------------------------------------------------- | ---------------------------------------------------------- | -------------------------- |
| OI-01 | ~~Alta~~ **Resuelto ([ADR-014](../04-adr/ADR-014-global-hotkeys.md))**                   | Conflictos de atajos con Teams/Slack                       | overlay-windows, M1        |
| OI-02 | ~~Alta~~ **Resuelto para v1 ([ADR-016](../04-adr/ADR-016-capture-consent-and-echo.md))** | Sin cancelación de eco (AEC)                               | audio-engine, M2           |
| OI-03 | ~~Alta~~ **Resuelto ([ADR-011](../04-adr/ADR-011-v1-fast-path-only.md))**                | Ruta cloud → Agent Bridge = superficie de ejecución remota | agents, ADR-007            |
| OI-04 | ~~Alta~~ **Resuelto ([ADR-012](../04-adr/ADR-012-direct-asr-ephemeral-token.md))**       | Orden de milestones: M3/M4 dependen de M5                  | roadmap                    |
| OI-05 | ~~Media~~ **Resuelto ([ADR-012](../04-adr/ADR-012-direct-asr-ephemeral-token.md))**      | Salto extra del audio por el gateway                       | high-level, transcription  |
| OI-06 | Alta                                                                                     | Fin de turno y presupuesto de latencia sin definir         | suggestion-engine, metrics |
| OI-07 | Alta                                                                                     | Consentimiento, RGPD y retención de proveedores            | security-privacy           |
| OI-08 | Media                                                                                    | Eventos realtime incompletos                               | realtime-events            |
| OI-09 | ~~Media~~ **Resuelto ([ADR-013](../04-adr/ADR-013-json-schema-contracts.md))**           | Contratos compartidos Rust ↔ TypeScript                    | contracts, repo-structure  |
| OI-10 | Media                                                                                    | Huecos del modelo de datos                                 | data-model                 |
| OI-11 | Baja                                                                                     | Incoherencias menores del texto                            | varios                     |
| OI-12 | Media                                                                                    | Aspectos operativos ausentes                               | M7                         |
| OI-13 | Media (mitigado por [ADR-011](../04-adr/ADR-011-v1-fast-path-only.md))                   | Estimación optimista                                       | roadmap                    |
| OI-14 | Media                                                                                    | Datos sin verificar                                        | transcription, costs       |

---

<a id="oi-01"></a>

## OI-01 — Conflictos de atajos

> ✅ **Resuelto por [ADR-014](../04-adr/ADR-014-global-hotkeys.md).**

`Ctrl+Shift+M` es silenciar/activar micrófono en Teams. `Ctrl+Shift+A` probablemente contesta videollamadas en Teams (verificar). `Ctrl+Enter` envía mensajes en Teams y Slack. `Esc` como atajo global se lo quita a todas las aplicaciones.
**Propuesta:** un modificador propio (p. ej. `Ctrl+Alt+…`) y que `Esc` solo funcione cuando el overlay tiene el foco.

<a id="oi-02"></a>

## OI-02 — Cancelación de eco

> ✅ **Resuelto para v1 por [ADR-016](../04-adr/ADR-016-capture-consent-and-echo.md):** aviso de eco y auriculares recomendados; la cancelación real queda para después.

Sin auriculares, el micrófono capta el audio del sistema: transcripción duplicada, hablante mal atribuido y preguntas falsas. El §12 menciona el eco, pero el pipeline de audio no lo incluye.
**Propuesta:** AEC en M2 (p. ej. WebRTC AEC3) o, como mínimo, deduplicación y documentar la limitación.

<a id="oi-03"></a>

## OI-03 — Ejecución remota vía Agent Bridge

> ✅ **Resuelto por [ADR-011](../04-adr/ADR-011-v1-fast-path-only.md).**

Si el gateway se ve comprometido, puede enviar tareas al Bridge y ejecutar cosas en el PC del usuario. El Session Manager ya habla con el Bridge en local, así que la ruta por la nube es redundante.
**Propuesta (v1):** los agentes se orquestan solo en local, con aprobación en el overlay; la nube solo sirve los LLM. Si se mantiene la ruta cloud, añadir aprobación local obligatoria y firma de cada petición.

<a id="oi-04"></a>

## OI-04 — Orden de milestones

> ✅ **Resuelto por [ADR-012](../04-adr/ADR-012-direct-asr-ephemeral-token.md).**

M3 (transcripción) y M4 (sugerencias) necesitan el gateway, que llega en M5.
**Propuesta:** adelantar un gateway mínimo a M3, o que M3 conecte directamente con el proveedor ASR.

<a id="oi-05"></a>

## OI-05 — Salto extra del audio

> ✅ **Resuelto por [ADR-012](../04-adr/ADR-012-direct-asr-ephemeral-token.md).**

Escritorio → gateway → ASR añade latencia y ancho de banda en el servidor.
**Propuesta:** el gateway emite un token temporal y el escritorio envía el audio directamente al ASR. Verificar que el proveedor elegido lo soporta.

<a id="oi-06"></a>

## OI-06 — Fin de turno y presupuesto de latencia

No se define cómo saber que el interlocutor terminó la pregunta, que es la parte más difícil para cumplir P95 < 2,5 s. Falta repartir el tiempo entre fases (finalizar la transcripción, detectar la pregunta, primer token, render). Los < 300 ms de detección no se alcanzan con una llamada a un LLM.
**Propuesta:** reglas heurísticas + modelo pequeño, y un presupuesto de latencia por fase.

<a id="oi-07"></a>

## OI-07 — Consentimiento y cumplimiento legal

El producto envía la voz de terceros a la nube y muestra una ventana oculta a la captura que sugiere respuestas. Hay jurisdicciones que exigen el consentimiento de todas las partes; aplica el RGPD; hay que conocer la retención y el uso de datos de los proveedores ASR/LLM (acuerdos de retención cero). Además, existe riesgo de uso para hacer trampa en entrevistas.
**Propuesta:** un ADR dedicado y una sección en `threat-model.md`.

<a id="oi-08"></a>

## OI-08 — Eventos realtime incompletos

Faltan `suggestion.cancelled`, `agent.failed`, `agent.cancelled`, `agent.approval_required`, `session.state` y `audio.level`. Tampoco hay número de secuencia ni reanudación tras reconectar. `transcript.delta` y `transcript.final` repiten el campo `status`.

<a id="oi-09"></a>

## OI-09 — Contratos Rust ↔ TypeScript

> ✅ **Resuelto por [ADR-013](../04-adr/ADR-013-json-schema-contracts.md).**

Rust no puede usar tipos TS. `packages/contracts` y `shared-types` se solapan.
**Propuesta:** una única fuente (JSON Schema, o generar TS desde Rust con `ts-rs`/`specta`) y unificar los paquetes.

<a id="oi-10"></a>

## OI-10 — Modelo de datos

- Falta la tabla `questions`, aunque `suggestions.question_id` la referencia.
- Falta una tabla de consumo, aunque existen `GET /v1/usage` y el módulo `usage`.
- No hay organizaciones, planes ni facturación pese a ser "Professional".
- `transcript_segments` no guarda `language` ni hablante.
- No se especifica cómo se buscará en la "documentación autorizada" (embeddings, pgvector).
- No se define qué vive en SQLite y qué en PostgreSQL, ni cómo se sincronizan.
- Contexto en memoria: se pierde al reiniciar y exige sesiones fijas a un servidor para escalar.

<a id="oi-11"></a>

## OI-11 — Incoherencias menores

- El §4.2 exige canales separados, pero su diagrama los junta en un "Audio Normalizer".
- El §12 pone "transcribir ambos canales por separado" como optimización, cuando duplica el coste.
- El gateway se llama `ai-gateway/` en el §7.1 y `apps/gateway` en el §14.

<a id="oi-12"></a>

## OI-12 — Aspectos operativos ausentes

Firma de código para Windows (SmartScreen), actualizaciones automáticas, autenticación de usuarios, informes de fallos y telemetría, varias pantallas y DPI, pruebas de audio con grabaciones de ejemplo, comportamiento sin conexión.

<a id="oi-13"></a>

## OI-13 — Estimación optimista

Las 5–8 semanas son optimistas, sobre todo M6 y M7; un rango de 10–14 semanas es más realista. Además, un agente tarda minutos, lo que limita su utilidad en mitad de una reunión.
**Propuesta:** v1 solo con Fast Path y el Agent Path después.

<a id="oi-14"></a>

## OI-14 — Datos sin verificar

El modelo preliminar `gpt-live-transcribe` queda sustituido por `gpt-4o-transcribe` / `gpt-4o-mini-transcribe` (verificado en [ADR-017](../04-adr/ADR-017-transcription-engine-design.md)). Queda pendiente verificar el precio vigente por minuto antes del lanzamiento.
