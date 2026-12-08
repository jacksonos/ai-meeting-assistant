---
id: M1
title: Desktop Overlay
source: §10
estimate: 3–5 días
status: pending
related: [../../01-architecture/desktop/overlay-windows.md, ../poc.md]
---

# M1 — Desktop Overlay

**Estimación:** 3–5 días

## Criterios de aceptación

- [ ] Aplicación ejecutable en Windows.
- [ ] Ventana transparente.
- [ ] Always on top.
- [ ] Tres estados visuales (Compact, Expanded, Hidden).
- [ ] Atajos globales según [ADR-014](../../04-adr/ADR-014-global-hotkeys.md), probados con teclado español (AltGr).
- [ ] Exclusión de capturas probada.
- [ ] Consumo de recursos medido.

**Bloqueante:** no avanzar sin validar la exclusión de captura en escenarios reales de compartir pantalla.

**Regla:** no avanzar al siguiente milestone si falla algún criterio.
