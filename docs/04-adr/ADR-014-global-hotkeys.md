---
id: ADR-014
title: Atajos globales con Ctrl+Alt
status: accepted
date: 2026-12-08
resolves: [OI-01]
related:
  [../01-architecture/desktop/overlay-windows.md, ../05-plan/milestones/M1-desktop-overlay.md]
---

# ADR-014: Atajos globales con Ctrl+Alt

## Estado

accepted (2026-12-08)

## Contexto

Los atajos del plan chocan con las apps de reuniones: `Ctrl+Shift+M` silencia el micrófono en Teams, `Ctrl+Shift+A` probablemente contesta videollamadas en Teams y `Ctrl+Enter` envía mensajes en Teams y Slack. Un `Esc` global se lo quitaría a todas las aplicaciones.

## Decisión

| Atajo              | Acción                                                      | Alcance                          |
| ------------------ | ----------------------------------------------------------- | -------------------------------- |
| Ctrl + Alt + Space | Mostrar / ocultar                                           | Global                           |
| Ctrl + Alt + P     | Pausar / reanudar audio                                     | Global                           |
| Ctrl + Alt + Enter | Solicitar nueva respuesta                                   | Global                           |
| Ctrl + Alt + G     | Activar modo Agent (reservado; no entra en v1, ver ADR-011) | Global                           |
| Esc                | Cerrar vista expandida                                      | **Solo con el overlay enfocado** |

Todos son configurables. Al registrarlos, la app detecta si fallan por conflicto y avisa al usuario.

## Alternativas consideradas

1. **Mantener los atajos del plan:** se descartan por los conflictos con Teams y Slack.

## Consecuencias

- No interfiere con los atajos de Teams ni de Slack.
- En algunas distribuciones de teclado, `Ctrl+Alt` equivale a `AltGr` y puede chocar con la escritura de caracteres. Hay que probarlo con teclado español y documentarlo.
