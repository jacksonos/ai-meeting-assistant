---
title: Proof of Concept — Desktop Audio + Overlay
source: §15
status: proposed
priority: immediate
related:
  [
    milestones/M1-desktop-overlay.md,
    milestones/M2-audio-engine.md,
    ../04-adr/ADR-009-win32-capture-exclusion.md,
  ]
---

# Proof of Concept

No empezar implementando todos los módulos a la vez. Objetivo: demostrar que la aplicación puede capturar, procesar y presentar información **sin interferir con la reunión**.

## Tareas

- [ ] Crear aplicación Tauri + React.
- [ ] Crear ventana flotante transparente.
- [ ] Implementar always on top.
- [ ] Implementar `WDA_EXCLUDEFROMCAPTURE`.
- [ ] Capturar audio del sistema con WASAPI.
- [ ] Capturar micrófono simultáneamente.
- [ ] Mostrar indicador de actividad de audio.
- [ ] Probar exclusión en Teams, Meet y Zoom.

## Criterio de salida

1. La aplicación se ejecuta de forma estable en Windows.
2. El overlay permanece encima de otras ventanas.
3. El audio del sistema y el micrófono se capturan simultáneamente.
4. Los dos canales se identifican por separado.
5. La captura puede pausarse y reanudarse.
6. La exclusión de captura funciona en los escenarios documentados y sus limitaciones están registradas.
7. El consumo de CPU y memoria está medido.

Después: pipeline de transcripción → motor de respuestas.
