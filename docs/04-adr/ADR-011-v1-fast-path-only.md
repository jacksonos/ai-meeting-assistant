---
id: ADR-011
title: La v1 solo incluye el Fast Path; el Agent Path pasa a una versión posterior
status: accepted
date: 2026-12-08
amends: [ADR-006, ADR-007]
resolves: [OI-03, OI-13]
related:
  [
    ADR-006-fast-path-agent-path.md,
    ADR-007-local-agent-bridge.md,
    ../05-plan/roadmap.md,
    ../08-review/open-issues.md,
  ]
---

# ADR-011: La v1 solo incluye el Fast Path

## Estado

accepted (2026-12-08)

## Contexto

- La ruta cloud → Local Agent Bridge abre una superficie de ejecución remota en el PC del usuario (OI-03).
- Un agente tarda minutos en responder, lo que limita su utilidad en mitad de una reunión.
- La estimación de 5–8 semanas es optimista y M6 es el milestone más largo y arriesgado (OI-13).

## Decisión

- La v1 entrega solo el **Fast Path**: sugerencias generadas con llamadas directas a las APIs de los modelos.
- **M6 (Agent Bridge)** sale de la v1 y pasa a una versión posterior.
- Cuando se retome, los agentes se orquestarán **solo en local**: los lanza y aprueba la app de escritorio, y la nube nunca les envía tareas. Esto se formalizará en un ADR que reemplace a ADR-007.
- Los contratos de agentes (`AgentAdapter`, eventos `agent.*`, `/v1/agents*`) se mantienen documentados, pero no se implementan en v1.

## Alternativas consideradas

1. **Agentes solo en local dentro de v1:** elimina el riesgo de ejecución remota, pero mantiene el coste y el retraso de M6.
2. **Plan original (la nube envía tareas al Bridge):** máxima flexibilidad, pero con la superficie de ataque cloud → local.

## Consecuencias

- La v1 es más pequeña y segura, y se entrega antes.
- El módulo `agents/` del gateway, `packages/agent-protocol` y el atajo de modo agente no se implementan en v1.
- No hay que construir aprobación de tareas ni sandboxing en v1.
