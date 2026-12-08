---
id: ADR-010
title: No almacenar audio por defecto
status: proposed
source: §13 (título); contenido derivado de las secciones indicadas en "Contexto"
related: [../03-security/security-privacy.md, ../01-architecture/desktop/audio-engine.md]
---

# ADR-010: No almacenar audio por defecto

## Estado

proposed

## Contexto

El producto procesa conversaciones de terceros; minimizar los datos reduce el riesgo legal y de privacidad (§1, §8).

## Decisión

No guardar audio por defecto. Transcripciones e historial opcionales, con retención configurable. El pipeline no puede depender de grabar la reunión en un archivo.

## Alternativas consideradas

_No documentadas en el plan original. TODO: completar antes de pasar a `accepted`._

## Consecuencias

- Menor riesgo y menor almacenamiento.
- No se puede reprocesar el audio después.
