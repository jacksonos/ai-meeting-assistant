---
title: Roadmap e implementación
source: §10
status: proposed
related: [poc.md, milestones/]
---

# Roadmap

Estimaciones orientativas para **un desarrollador con asistencia de agentes de código**. No incluyen esperas de revisiones externas ni certificación comercial.

| Milestone | Trabajo                        | Estimación | Doc                                            |
| --------- | ------------------------------ | ---------: | ---------------------------------------------- |
| M0        | Arquitectura y skeleton        |   2–3 días | [M0](milestones/M0-architecture-foundation.md) |
| M1        | Desktop y overlay              |   3–5 días | [M1](milestones/M1-desktop-overlay.md)         |
| M2        | Captura de audio               |   4–6 días | [M2](milestones/M2-audio-engine.md)            |
| M3        | Transcripción cloud            |   3–5 días | [M3](milestones/M3-transcription.md)           |
| M4        | Context y suggestions          |   4–6 días | [M4](milestones/M4-suggestion-engine.md)       |
| M5        | Gateway y proveedores          |   4–6 días | [M5](milestones/M5-ai-gateway.md)              |
| M6        | Agent Bridge                   |   5–7 días | [M6](milestones/M6-agent-bridge.md)            |
| M7        | Seguridad, pruebas y packaging |   4–6 días | [M7](milestones/M7-professional-release.md)    |

**Estimación global:** unas 5–8 semanas, según la complejidad de la captura de audio y de las integraciones.

## Alcance v1 y orden de ejecución (vigente)

Decidido en [ADR-011](../04-adr/ADR-011-v1-fast-path-only.md) y [ADR-012](../04-adr/ADR-012-direct-asr-ephemeral-token.md):

| Orden | Milestone                  | Depende de | Nota                                                                                  |
| ----- | -------------------------- | ---------- | ------------------------------------------------------------------------------------- |
| 1     | M0 Architecture Foundation | —          | Incluye contratos JSON Schema ([ADR-013](../04-adr/ADR-013-json-schema-contracts.md)) |
| 2     | M1 Desktop Overlay         | M0         | Parte del [PoC](poc.md); atajos de [ADR-014](../04-adr/ADR-014-global-hotkeys.md)     |
| 3     | M2 Audio Engine            | M0         | Parte del [PoC](poc.md)                                                               |
| 4     | M3 Transcription           | M2         | Incluye un gateway mínimo: autenticación + `POST /v1/transcription/token`             |
| 5     | M5 AI Gateway              | M3         | Antes que M4: el Suggestion Engine corre en el gateway                                |
| 6     | M4 Suggestion Engine       | M5         |                                                                                       |
| 7     | M7 Professional Release    | M4         |                                                                                       |
| —     | M6 Agent Bridge            | —          | **Post-v1**                                                                           |

Los IDs de milestone se mantienen por trazabilidad con el plan original; el orden de ejecución es el de esta tabla.

**Regla:** no pasar al siguiente milestone si fallan los criterios de aceptación.

> Sin M6, la suma queda en ~4,5–7 semanas según el plan original. La revisión ([OI-13](../08-review/open-issues.md#oi-13)) la considera optimista.
