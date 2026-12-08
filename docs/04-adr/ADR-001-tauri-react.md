---
id: ADR-001
title: Tauri 2 + React para la aplicación de escritorio
status: proposed
source: §13 (título); contenido derivado de las secciones indicadas en "Contexto"
related:
  [
    ../01-architecture/tech-stack.md,
    ../01-architecture/desktop/overview.md,
    ADR-002-rust-native-core.md,
  ]
---

# ADR-001: Tauri 2 + React para la aplicación de escritorio

## Estado

proposed

## Contexto

El overlay necesita ventanas nativas de Windows (transparencia, always-on-top, exclusión de capturas) y una UI que se pueda iterar rápido. Objetivos de idle: < 3% CPU y < 150 MB RAM (§3, §11).

## Decisión

Usar Tauri 2 como shell de escritorio, con frontend React + TypeScript + Tailwind CSS y núcleo en Rust.

## Alternativas consideradas

_No documentadas en el plan original. TODO: completar antes de pasar a `accepted`._

## Consecuencias

- UI web iterable con React; acceso nativo vía comandos Rust.
- Menor huella que un runtime con navegador embebido completo.
- Requiere puente Rust ↔ TypeScript para contratos compartidos.
