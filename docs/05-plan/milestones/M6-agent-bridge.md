---
id: M6
title: Agent Bridge
source: §10
estimate: 5–7 días
status: deferred-post-v1
related: [../../01-architecture/cloud-gateway/agents.md, ../../03-security/security-privacy.md]
---

# M6 — Agent Bridge

**Estimación:** 5–7 días

> **Aplazado a después de v1** ([ADR-011](../../04-adr/ADR-011-v1-fast-path-only.md)). Al retomarlo, la orquestación será solo local, con aprobación en el overlay.

## Criterios de aceptación

- [ ] Registro de agentes.
- [ ] Conexión segura.
- [ ] Integración inicial Codex.
- [ ] Integración inicial Claude Code.
- [ ] Ejecución de tareas autorizadas.
- [ ] Progreso y cancelación.
- [ ] Manejo de errores y timeouts.

**Regla:** no avanzar al siguiente milestone si falla algún criterio.
