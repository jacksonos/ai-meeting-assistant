---
id: ADR-007
title: Agent Bridge local
status: proposed
source: §13 (título); contenido derivado de las secciones indicadas en "Contexto"
related: [../01-architecture/cloud-gateway/agents.md, ../03-security/security-privacy.md]
---

# ADR-007: Agent Bridge local

## Estado

proposed. **Aplazado a después de v1** por [ADR-011](ADR-011-v1-fast-path-only.md); cuando se retome, la orquestación será solo local.

## Contexto

Los agentes de programación necesitan repos, archivos y herramientas locales, que no deben exponerse a un servidor remoto (§6.3).

## Decisión

Ejecutar los agentes en la PC del usuario mediante un Local Agent Bridge con adapters (Claude Code, Codex App Server, otros). El Bridge abre una conexión saliente y autenticada hacia el gateway.

## Alternativas consideradas

_No documentadas en el plan original. TODO: completar antes de pasar a `accepted`._

## Consecuencias

- No se expone ningún servidor local a Internet.
- Toda tarea requiere autorización explícita, allowlist, timeouts, cancelación y aislamiento.
- Abre una superficie de ataque cloud → local (ver open-issues OI-03).
