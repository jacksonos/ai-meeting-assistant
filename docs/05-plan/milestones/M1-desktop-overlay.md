---
id: M1
title: Desktop Overlay
source: §10
estimate: 3–5 días
status: in-progress
related: [../../01-architecture/desktop/overlay-windows.md, ../poc.md]
---

# M1 — Desktop Overlay

**Estimación:** 3–5 días

## Criterios de aceptación

Leyenda: [x] implementado y verificado · [~] implementado, pendiente de prueba en Windows · [ ] pendiente.

- [~] Aplicación ejecutable en Windows (compila en CI `windows-latest`).
- [~] Ventana transparente.
- [~] Always on top.
- [~] Tres estados visuales (Compact, Expanded, Hidden).
- [~] Atajos globales según [ADR-014](../../04-adr/ADR-014-global-hotkeys.md), probados con teclado español (AltGr).
- [~] Exclusión de capturas probada: implementada; matriz de pruebas en [capture-exclusion-tests](../../06-quality/capture-exclusion-tests.md).
- [~] Consumo de recursos medido: script listo ([performance-metrics](../../06-quality/performance-metrics.md#cómo-medir-cpu-y-ram-en-idle-m1)); falta ejecutarlo.

**Bloqueante:** no avanzar sin validar la exclusión de captura en escenarios reales de compartir pantalla.

## Cómo verificar en Windows

1. `pnpm install && pnpm dev:desktop`.
2. El overlay aparece arriba a la derecha, sin bordes, transparente y encima de todo.
3. Expandir/contraer (botón y `Esc`), ocultar (botón) y `Ctrl+Alt+Space` para mostrar u ocultar.
4. `Ctrl+Alt+P` → "Audio en pausa". `Ctrl+Alt+Enter` → muestra el overlay si estaba oculto y "Respuesta solicitada".
5. Rellenar la [matriz de exclusión de captura](../../06-quality/capture-exclusion-tests.md).
6. Medir recursos con `apps/desktop/scripts/measure-resources.ps1` y anotarlo en [performance-metrics](../../06-quality/performance-metrics.md).
7. Comprobar si el atajo le quita el foco a Teams o Meet (ver [overlay-windows](../../01-architecture/desktop/overlay-windows.md#implementación-m1)).

**Regla:** no avanzar al siguiente milestone si falla algún criterio.
