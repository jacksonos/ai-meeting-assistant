---
id: ADR-013
title: JSON Schema como fuente única de contratos
status: accepted
date: 2026-12-08
resolves: [OI-09]
related: [../02-api/contracts.md, ../01-architecture/repo-structure.md]
---

# ADR-013: JSON Schema como fuente única de contratos

## Estado

accepted (2026-12-08)

## Contexto

Los contratos se comparten entre Rust (núcleo de escritorio), TypeScript (UI) y TypeScript (gateway). Rust no puede usar tipos TS, y el plan tenía dos paquetes que se solapaban (`contracts`, `shared-types`).

## Decisión

- Los contratos se definen en **JSON Schema** dentro de `packages/contracts/schemas/`.
- A partir de ellos se **generan** los tipos TypeScript (para la UI y el gateway) y los tipos Rust (para `src-tauri`). El código generado no se edita a mano.
- Se elimina `packages/shared-types`.
- Las herramientas concretas de generación se eligen en M0 y se documentan en `packages/contracts/README.md`.
- CI comprueba que los tipos generados están al día con los esquemas.

## Alternativas consideradas

1. **Generar desde Rust (ts-rs/specta):** más simple, pero el gateway dependería del código Rust.
2. **Tipos a mano en cada lenguaje:** rápido al inicio, con alto riesgo de que diverjan.

## Consecuencias

- Una sola fuente de verdad, neutral para los dos lenguajes.
- Hay un paso de generación en el build y en CI.
- JSON Schema expresa peor algunas construcciones (uniones discriminadas, `AsyncIterable`). Las interfaces de comportamiento (`LLMProvider`, `AgentAdapter`) se quedan como código TS/Rust; solo los **mensajes y datos** van en el esquema.
