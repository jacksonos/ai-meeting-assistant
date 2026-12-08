---
title: Pruebas de exclusión de captura
source: M1 (criterio "Exclusión de capturas probada"), ADR-009
status: pending
related:
  [
    ../04-adr/ADR-009-win32-capture-exclusion.md,
    ../01-architecture/desktop/overlay-windows.md,
    ../05-plan/milestones/M1-desktop-overlay.md,
  ]
---

# Pruebas de exclusión de captura

`WDA_EXCLUDEFROMCAPTURE` solo afecta a los métodos de captura que respetan la afinidad de pantalla. Esta matriz registra el comportamiento **real** en cada caso. Es bloqueante para cerrar M1.

## Preparación

1. Windows 10 2004+ / Windows 11. Anotar la versión exacta (`winver`).
2. `pnpm dev:desktop`. El badge del overlay debe decir **"Oculto en capturas"**. Si dice "Exclusión no aplicada", anotar el error (pasar el ratón por encima del badge).
3. Para cada caso: compartir o capturar la pantalla completa con el overlay visible encima de otra ventana, y comprobar qué ve el otro lado o qué queda en la imagen.
4. Repetir el caso con la exclusión **desactivada** (Expandir → Privacidad) para confirmar que la prueba detecta el overlay.

## Resultados

Leyenda: ✅ el overlay no aparece · ⚠️ aparece como rectángulo negro o vacío · ❌ el overlay se ve · — no probado

| Método                             | Modo                        | Exclusión ON | Exclusión OFF (control) | Notas |
| ---------------------------------- | --------------------------- | ------------ | ----------------------- | ----- |
| Microsoft Teams (app)              | Compartir pantalla completa | —            | —                       |       |
| Microsoft Teams (app)              | Compartir ventana           | —            | —                       |       |
| Google Meet (Chrome/Edge)          | Pantalla completa           | —            | —                       |       |
| Zoom (app)                         | Pantalla completa           | —            | —                       |       |
| OBS Studio                         | Captura de pantalla         | —            | —                       |       |
| Herramienta Recortes / Win+Shift+S | Pantalla completa           | —            | —                       |       |
| Tecla Impr Pant                    | —                           | —            | —                       |       |
| Xbox Game Bar (Win+Alt+R)          | Grabación                   | —            | —                       |       |

Entorno de prueba: Windows ____ (build ____), GPU ____, monitores ____, fecha ____.

## Limitaciones conocidas

- Las capturas que no usan las APIs de composición de Windows (p. ej. una cámara apuntando a la pantalla, o algunos drivers de captura de hardware) no se ven afectadas.
- No es DRM: la documentación del producto no debe prometer invisibilidad (ADR-009).
