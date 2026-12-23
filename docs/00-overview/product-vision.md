---
title: Visión del producto y requisitos
source: §1
status: proposed
related: [glossary.md, ../01-architecture/high-level.md]
---

# Visión del producto

AI Meeting Copilot es una aplicación de escritorio que escucha el audio de reuniones en tiempo real, comprende el contexto de la conversación y propone respuestas breves y contextualizadas mediante un overlay flotante.

El producto es un **copiloto de baja latencia**, no un agente autónomo pesado. Flujo principal: **escuchar → comprender → sugerir**. Las tareas complejas (investigación, consulta de documentación, análisis de código) se delegan opcionalmente a agentes.

## Decisiones de producto

| Decisión          | Definición                                                                   |
| ----------------- | ---------------------------------------------------------------------------- |
| Sistema operativo | Windows 11; Ubuntu con GNOME ([ADR-022](../04-adr/ADR-022-linux-support.md)) |
| Captura de audio  | Audio del sistema + micrófono                                                |
| Procesamiento     | Cloud                                                                        |
| Integración IA    | APIs + agentes CLI                                                           |
| Screen sharing    | Exclusión de capturas compatibles                                            |
| Alcance           | Professional                                                                 |

## Requisitos principales

| ID  | Requisito                                                        |
| --- | ---------------------------------------------------------------- |
| R1  | Capturar audio del sistema y micrófono simultáneamente.          |
| R2  | Transcribir audio de forma incremental.                          |
| R3  | Mantener contexto inmediato y acumulado de la reunión.           |
| R4  | Detectar preguntas e intervenciones relevantes.                  |
| R5  | Proponer hasta tres respuestas rápidas.                          |
| R6  | Mostrar las sugerencias en un overlay flotante.                  |
| R7  | Mostrar, ocultar, pausar y solicitar respuestas mediante atajos. |
| R8  | Intercambiar proveedores de transcripción y modelos LLM.         |
| R9  | Integrar agentes locales como Claude Code y Codex.               |
| R10 | No almacenar audio por defecto.                                  |
| R11 | Permitir configurar la retención de transcripciones e historial. |

> Los IDs R1–R11 son añadidos para trazabilidad; el original es una lista sin numerar.
