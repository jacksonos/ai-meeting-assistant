---
id: M5
title: AI Gateway
source: §10
estimate: 4–6 días
status: pending
related: [../../01-architecture/cloud-gateway/overview.md, ../../02-api/rest.md]
---

# M5 — AI Gateway

**Estimación:** 4–6 días

> Se ejecuta **antes que M4** ([roadmap](../roadmap.md)). Amplía el gateway mínimo de M3.

## Criterios de aceptación

- [ ] API unificada.
- [ ] Dos proveedores LLM iniciales.
- [ ] Un proveedor ASR (emisión de tokens y control de consumo).
- [ ] Recepción por WebSocket de los eventos `transcript.*` enviados por el escritorio.
- [ ] Model routing.
- [ ] Gestión de credenciales.
- [ ] Control de consumo.
- [ ] Observabilidad de latencia.

**Regla:** no avanzar al siguiente milestone si falla algún criterio.
