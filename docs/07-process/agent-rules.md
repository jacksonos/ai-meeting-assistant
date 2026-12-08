---
title: Reglas para agentes de desarrollo
source: §16
status: active
audience: agentes de código (Claude Code, Codex, etc.)
---

# Reglas para agentes de desarrollo

1. No cambiar decisiones arquitectónicas sin documentar una propuesta de ADR ([04-adr](../04-adr/README.md)).
2. Trabajar por milestone y en tareas pequeñas ([05-plan](../05-plan/roadmap.md)).
3. No implementar proveedores directamente en el dominio (adapters en infraestructura).
4. Mantener los contratos compartidos entre desktop y gateway ([contracts](../02-api/contracts.md)).
5. Escribir pruebas para la lógica de negocio y los adapters.
6. No almacenar audio por defecto.
7. No ejecutar comandos de agentes a partir de transcripciones sin autorización.
8. No pasar al siguiente milestone si fallan los criterios de aceptación.
9. Documentar las limitaciones de Windows y de los proveedores.
10. Mantener un registro de decisiones, pruebas y deuda técnica.

## Flujo de lectura recomendado para una tarea

1. [README](../README.md) → localizar los archivos relevantes.
2. Milestone activo en `05-plan/milestones/`.
3. Doc del componente en `01-architecture/` y sus contratos en `02-api/`.
4. ADRs relacionados (frontmatter `related`).
5. [open-issues](../08-review/open-issues.md) para riesgos conocidos.
