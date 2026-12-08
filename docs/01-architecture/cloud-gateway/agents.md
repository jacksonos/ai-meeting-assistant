---
title: Agent Path y Local Agent Bridge
source: §6.2, §6.3
status: proposed
related:
  [
    ../../02-api/contracts.md,
    ../../03-security/security-privacy.md,
    ../../04-adr/ADR-006-fast-path-agent-path.md,
    ../../04-adr/ADR-007-local-agent-bridge.md,
    ../../05-plan/milestones/M6-agent-bridge.md,
  ]
---

# Agent Path

> **Fuera de v1** por [ADR-011](../../04-adr/ADR-011-v1-fast-path-only.md). Cuando se retome, la orquestación será **solo local**: la app de escritorio lanza y aprueba las tareas, y la nube no envía tareas al Bridge. Lo que sigue describe el plan original como referencia.

Para tareas complejas:

- Consultar repositorios.
- Revisar documentación.
- Analizar código.
- Investigar soluciones.
- Consultar archivos de proyectos.
- Preparar respuestas que requieran información externa.

# Local Agent Bridge

Los agentes de programación se ejecutan preferentemente en la PC del usuario (necesitan repos, archivos, herramientas y entornos locales).

```text
Cloud Agent Orchestrator
          |
          | Authenticated outbound connection
          v
Local Agent Bridge (Windows)
          |
          +-- Claude Code adapter
          +-- Codex App Server adapter
          +-- Other adapters
```

- El gateway puede **solicitar** una tarea; la ejecución real ocurre **localmente**.
- La conexión es **saliente** desde Windows: no se expone un servidor local a Internet.
- Contrato: `AgentAdapter` → ver [contracts](../../02-api/contracts.md#agentadapter).

## Integraciones

| Agente      | Integración                                                         |
| ----------- | ------------------------------------------------------------------- |
| Claude Code | Agent SDK oficial o interfaz programática soportada                 |
| Codex       | App Server                                                          |
| Antigravity | Adapter experimental, sujeto a disponibilidad de interfaz soportada |
| Otros       | CLI, SDK o protocolo compatible                                     |

## Restricciones de seguridad (obligatorias)

- **Nunca** construir un adapter que ejecute comandos arbitrarios provenientes de una transcripción.
- Toda tarea de agente requiere: **autorización explícita, permisos limitados (allowlist), timeouts, cancelación y aislamiento**.
- Repositorios: solo acceso explícitamente autorizado.

> Ver [open-issues OI-03](../../08-review/open-issues.md#oi-03) sobre la ruta cloud → bridge.
