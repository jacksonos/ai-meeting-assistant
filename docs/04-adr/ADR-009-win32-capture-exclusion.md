---
id: ADR-009
title: Exclusión de captura con Win32
status: proposed
source: §13 (título); contenido derivado de las secciones indicadas en "Contexto"
related: [../01-architecture/desktop/overlay-windows.md, ../05-plan/poc.md]
---

# ADR-009: Exclusión de captura con Win32

## Estado

proposed

## Contexto

El overlay no debería aparecer al compartir pantalla, en la medida en que lo permita la plataforma (§5.2).

## Decisión

Usar `SetWindowDisplayAffinity(HWND, WDA_EXCLUDEFROMCAPTURE)` (Windows 10 2004+), junto con un atajo de ocultación instantánea y un modo privado.

## Alternativas consideradas

_No documentadas en el plan original. TODO: completar antes de pasar a `accepted`._

## Consecuencias

- No garantiza invisibilidad universal ni es DRM: depende del método de captura.
- Hay que probarlo en Teams, Meet y Zoom y documentar las limitaciones.
- Nunca prometer invisibilidad total.
