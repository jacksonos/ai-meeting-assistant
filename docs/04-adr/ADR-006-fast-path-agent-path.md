---
id: ADR-006
title: Separar Fast Path y Agent Path
status: proposed
source: §13 (título); contenido derivado de las secciones indicadas en "Contexto"
related:
  [
    ../01-architecture/cloud-gateway/suggestion-engine.md,
    ../01-architecture/cloud-gateway/agents.md,
  ]
---

# ADR-006: Separar Fast Path y Agent Path

## Estado

proposed. El Agent Path queda fuera de v1 por [ADR-011](ADR-011-v1-fast-path-only.md).

## Contexto

Las sugerencias deben llegar en segundos (P95 < 2,5 s), mientras que las tareas con agentes (repos, documentación, código) son lentas y arriesgadas (§2, §6).

## Decisión

Las respuestas rápidas usan solo llamadas directas a APIs LLM (Fast Path). Las tareas complejas van por un Agent Path opcional y separado.

## Alternativas consideradas

_No documentadas en el plan original. TODO: completar antes de pasar a `accepted`._

## Consecuencias

- La latencia del Fast Path no depende de los agentes.
- Los agentes pueden fallar o tardar sin bloquear las sugerencias.
- Hay dos flujos que mantener.
