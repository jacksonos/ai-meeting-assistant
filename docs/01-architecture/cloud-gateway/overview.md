---
title: AI Gateway — visión y módulos
source: §6 (intro), §7.1
status: proposed
related:
  [
    transcription.md,
    context-engine.md,
    suggestion-engine.md,
    agents.md,
    ../../02-api/rest.md,
    ../../04-adr/ADR-005-independent-ai-gateway.md,
  ]
---

# AI Gateway

El gateway **no** es un simple proxy HTTP: es el centro de coordinación de proveedores, contexto, sesiones, sugerencias y agentes.

Stack: Node.js + TypeScript + Fastify, WebSocket/SSE, PostgreSQL.

## Módulos

```text
ai-gateway/
├── src/
│   ├── modules/
│   │   ├── authentication/
│   │   ├── sessions/
│   │   ├── transcription/
│   │   ├── context/
│   │   ├── suggestions/
│   │   ├── llm-router/
│   │   ├── agents/          (post-v1, ADR-011)
│   │   └── usage/
│   ├── providers/
│   │   ├── transcription/   (solo emisión de tokens, ADR-012)
│   │   │   ├── openai/
│   │   │   └── provider.interface.ts
│   │   ├── llm/
│   │   │   ├── anthropic/
│   │   │   ├── openai/
│   │   │   ├── google/
│   │   │   └── llm.interface.ts
│   ├── infrastructure/
│   │   ├── database/
│   │   ├── websocket/
│   │   ├── logging/
│   │   └── security/
│   └── main.ts
└── tests/
```

> En la estructura del monorepo ([repo-structure](../repo-structure.md)) este paquete vive en `apps/gateway/`.

## Arquitectura hexagonal

| Capa           | Contenido                        |
| -------------- | -------------------------------- |
| Domain         | Reglas de negocio                |
| Application    | Casos de uso                     |
| Infrastructure | APIs, base de datos y conexiones |
| Presentation   | HTTP y WebSockets                |

Los proveedores **no** se implementan en el dominio; entran como adapters de infraestructura.

## Estado en memoria

El contexto activo de una reunión se mantiene en memoria del gateway inicialmente. No se escribe cada token en PostgreSQL. Redis no es necesario en el primer despliegue.
