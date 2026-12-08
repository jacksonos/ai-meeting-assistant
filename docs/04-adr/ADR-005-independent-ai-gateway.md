---
id: ADR-005
title: AI Gateway independiente
status: proposed
source: §13 (título); contenido derivado de las secciones indicadas en "Contexto"
related: [../01-architecture/cloud-gateway/overview.md, ../02-api/rest.md]
---

# ADR-005: AI Gateway independiente

## Estado

proposed. Por [ADR-012](ADR-012-direct-asr-ephemeral-token.md) el audio no pasa por el gateway; este recibe solo texto.

## Contexto

Hay que coordinar varios proveedores ASR y LLM, el contexto, las sesiones, las sugerencias, los agentes y el consumo, sin acoplar el frontend a ningún proveedor (§6, §7).

## Decisión

Construir un gateway propio en Node.js + TypeScript + Fastify, con WebSocket, PostgreSQL y arquitectura hexagonal. Sin Kubernetes, Redis ni microservicios en v1.

## Alternativas consideradas

_No documentadas en el plan original. TODO: completar antes de pasar a `accepted`._

## Consecuencias

- Un único punto para credenciales, routing de modelos, consumo y observabilidad.
- El contexto activo vive en memoria: v1 no escala horizontalmente sin sesiones fijas.
- Es infraestructura que hay que operar.
