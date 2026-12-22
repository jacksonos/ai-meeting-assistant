---
title: Índice de documentación — AI Meeting Copilot
status: proposed
version: 1.0
date: 2026-12-08
source: _source/AI_Meeting_Copilot_Architecture_Plan.md
---

# AI Meeting Copilot — Índice

Aplicación de escritorio para Windows 11 y Linux (Ubuntu con GNOME) que escucha reuniones (audio del sistema + micrófono), transcribe en streaming, detecta preguntas y propone hasta tres respuestas en un overlay flotante. Procesamiento en cloud; agentes de código (Claude Code, Codex) se ejecutan en local.

## Cómo usar esta documentación

- Cada archivo cubre **un solo tema** y declara en su frontmatter la sección del documento original (`source`) y su estado.
- Los **contratos TypeScript** viven solo en [`02-api/contracts.md`](02-api/contracts.md); el resto los referencia.
- Las **decisiones** viven en [`04-adr/`](04-adr/README.md). Cambiar una decisión exige un ADR nuevo.
- [`08-review/`](08-review/open-issues.md) contiene la revisión crítica del plan: **no** son decisiones aceptadas.
- `_source/` conserva el documento original sin cambios. No editarlo.

## Mapa

| Carpeta                                | Contenido                                          | Leer cuando…                                                      |
| -------------------------------------- | -------------------------------------------------- | ----------------------------------------------------------------- |
| [`00-overview/`](00-overview/)         | Visión, requisitos, glosario                       | Siempre, primero                                                  |
| [`01-architecture/`](01-architecture/) | Arquitectura, stack, desktop, gateway, datos, repo | Se diseña o implementa un componente                              |
| [`02-api/`](02-api/)                   | Contratos, REST, eventos realtime                  | Se toca comunicación desktop ↔ gateway ↔ proveedores              |
| [`03-security/`](03-security/)         | Seguridad y privacidad                             | Siempre que se manejen audio, transcripciones, secretos o agentes |
| [`04-adr/`](04-adr/)                   | Decisiones arquitectónicas                         | Antes de cambiar cualquier decisión                               |
| [`05-plan/`](05-plan/)                 | Roadmap, PoC y milestones M0–M7                    | Se planifica o ejecuta trabajo                                    |
| [`06-quality/`](06-quality/)           | Métricas de rendimiento y costes                   | Se mide, optimiza o presupuesta                                   |
| [`07-process/`](07-process/)           | Reglas para agentes y documentación pendiente      | Antes de trabajar como agente                                     |
| [`08-review/`](08-review/)             | Problemas abiertos detectados en revisión          | Se planifica o se escribe un ADR                                  |

## Árbol completo

```text
docs/
├── README.md
├── 00-overview/
│   ├── product-vision.md        §1
│   └── glossary.md              (derivado)
├── 01-architecture/
│   ├── high-level.md            §2
│   ├── tech-stack.md            §3
│   ├── data-model.md            §9
│   ├── repo-structure.md        §14
│   ├── desktop/
│   │   ├── overview.md          §4.1
│   │   ├── audio-engine.md      §4.2
│   │   └── overlay-windows.md   §5
│   └── cloud-gateway/
│       ├── overview.md          §6 intro, §7.1
│       ├── transcription.md     §4.3
│       ├── context-engine.md    §4.4
│       ├── suggestion-engine.md §4.5, §6.1
│       └── agents.md            §6.2, §6.3
├── 02-api/
│   ├── contracts.md             §4.3, §6.1, §6.3, §7.3
│   ├── rest.md                  §7.2
│   └── realtime-events.md       §7.3
├── 03-security/
│   └── security-privacy.md      §8
├── 04-adr/
│   ├── README.md                §13
│   └── ADR-001 … ADR-014        (011–014 accepted)
├── 05-plan/
│   ├── roadmap.md               §10
│   ├── poc.md                   §15
│   └── milestones/M0 … M7
├── 06-quality/
│   ├── performance-metrics.md   §11
│   └── costs.md                 §12
├── 07-process/
│   ├── agent-rules.md           §16
│   └── documentation-plan.md    §16
├── 08-review/
│   └── open-issues.md           (revisión)
└── _source/                     original intacto
```

## Decisiones vigentes (accepted)

| ADR                                                        | Efecto                                                                                   |
| ---------------------------------------------------------- | ---------------------------------------------------------------------------------------- |
| [ADR-011](04-adr/ADR-011-v1-fast-path-only.md)             | La v1 solo tiene Fast Path. Agent Bridge (M6) post-v1, con orquestación solo local.      |
| [ADR-012](04-adr/ADR-012-direct-asr-ephemeral-token.md)    | Audio directo escritorio → ASR con token temporal; el gateway recibe solo texto.         |
| [ADR-013](04-adr/ADR-013-json-schema-contracts.md)         | Contratos en JSON Schema con tipos TS y Rust generados.                                  |
| [ADR-014](04-adr/ADR-014-global-hotkeys.md)                | Atajos `Ctrl+Alt+…`; `Esc` solo con el overlay enfocado.                                 |
| [ADR-015](04-adr/ADR-015-audio-engine-design.md)           | Motor de audio: crate core + WASAPI, VAD por energía, cola que descarta lo antiguo.      |
| [ADR-016](04-adr/ADR-016-capture-consent-and-echo.md)      | Captura solo tras "Escuchar"; aviso de eco sin cancelación en v1.                        |
| [ADR-017](04-adr/ADR-017-transcription-engine-design.md)   | Transcripción directa con OpenAI Realtime (`gpt-4o-transcribe`) y gateway mínimo M3.     |
| [ADR-018](04-adr/ADR-018-ai-gateway-design.md)             | AI Gateway unificado: LLM router (OpenAI/Anthropic), sesiones, `/v1/realtime` y consumo. |
| [ADR-019](04-adr/ADR-019-suggestion-and-context-engine.md) | Context Engine y Suggestion Engine: detección heurística, 3 alternativas y cancelación.  |
| [ADR-020](04-adr/ADR-020-storage-updates-and-release.md)   | Persistencia local SQLite (`copilot-storage`), updates seguros y release NSIS/MSI.       |
| [ADR-022](04-adr/ADR-022-linux-support.md)                 | Linux (Ubuntu con GNOME): PulseAudio/PipeWire, XWayland, atajos de GNOME.                |
| [ADR-023](04-adr/ADR-023-gnome-capture-exclusion.md)       | GNOME 50: extensión opcional que oculta el overlay al compartir pantalla.                |

Orden de ejecución v1: M0 → M1 → M2 → M3 → M5 → M4 → M7 ([roadmap](05-plan/roadmap.md)).

## Resumen de la arquitectura (§17)

- **Desktop:** Tauri 2 + React + TypeScript; Rust + WASAPI + Win32.
- **Cloud:** Node.js + Fastify, WebSocket, PostgreSQL, ASR + LLM Gateway.
- **Agents:** Local Agent Bridge, Codex App Server, Claude Code SDK, adapters extensibles.
- **Principios:** baja latencia, proveedores modulares, privacy by default, extensibilidad de agentes, integración nativa con Windows.

**Prioridad inmediata:** construir y validar el [PoC de Windows](05-plan/poc.md). La captura simultánea de audio y la exclusión de captura deben probarse antes de invertir en el resto del sistema.
