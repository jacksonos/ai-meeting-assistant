---
title: Overlay e integración con Windows
source: §5
status: proposed
related:
  [
    ../../04-adr/ADR-009-win32-capture-exclusion.md,
    ../../04-adr/ADR-014-global-hotkeys.md,
    ../../05-plan/milestones/M1-desktop-overlay.md,
  ]
---

# Overlay e integración con Windows

## Estados visuales

| Estado   | Comportamiento                           |
| -------- | ---------------------------------------- |
| Compact  | Indicador de escucha y última sugerencia |
| Expanded | Transcripción y respuestas alternativas  |
| Hidden   | Ventana oculta                           |

## Exclusión de capturas

API Win32: `SetWindowDisplayAffinity(HWND, WDA_EXCLUDEFROMCAPTURE)`.

- Disponible desde Windows 10 versión 2004.
- Su efecto depende del mecanismo de captura; **no** garantiza invisibilidad universal ni funciona como DRM.

Mecanismos complementarios:

1. Exclusión nativa de captura.
2. Atajo para ocultar instantáneamente.
3. Modo privado con ocultación manual o bajo control del usuario.

**Restricción:** no prometer que la ventana será invisible en todos los métodos de grabación, captura o transmisión. Probar plataformas y mecanismos concretos y documentar resultados.

## Atajos iniciales

Definidos en [ADR-014](../../04-adr/ADR-014-global-hotkeys.md) (sustituye la tabla del plan original):

| Atajo              | Acción                          | Alcance                      |
| ------------------ | ------------------------------- | ---------------------------- |
| Ctrl + Alt + Space | Mostrar / ocultar               | Global                       |
| Ctrl + Alt + P     | Pausar / reanudar audio         | Global                       |
| Ctrl + Alt + Enter | Solicitar nueva respuesta       | Global                       |
| Ctrl + Alt + G     | Modo Agent (reservado, post-v1) | Global                       |
| Esc                | Cerrar vista expandida          | Solo con el overlay enfocado |

Los atajos deben ser configurables y detectar conflictos con otras aplicaciones.

> Pendiente: probar `Ctrl+Alt` frente a `AltGr` con teclado español (ver ADR-014).
