---
id: ADR-002
title: Rust para el núcleo nativo
status: proposed
source: §13 (título); contenido derivado de las secciones indicadas en "Contexto"
related: [../01-architecture/tech-stack.md, ADR-003-wasapi-audio.md]
---

# ADR-002: Rust para el núcleo nativo

## Estado

proposed

## Contexto

Audio en tiempo real, gestión de ventanas Win32, atajos globales y coordinación local requieren rendimiento y acceso a APIs nativas (§3, §4.2).

## Decisión

Implementar en Rust el audio, las ventanas, los atajos y la coordinación local. No usar Python como dependencia obligatoria.

## Alternativas consideradas

_No documentadas en el plan original. TODO: completar antes de pasar a `accepted`._

## Consecuencias

- Acceso directo a WASAPI y Win32.
- Comportamiento predecible para buffers de audio de baja latencia.
- Dos lenguajes en el monorepo (Rust + TypeScript).
