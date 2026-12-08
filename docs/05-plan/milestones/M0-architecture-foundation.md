---
id: M0
title: Architecture Foundation
source: §10
estimate: 2–3 días
status: in-progress
related: [../../01-architecture/repo-structure.md, ../../02-api/contracts.md]
---

# M0 — Architecture Foundation

**Estimación:** 2–3 días

**Objetivo:** establecer las bases del proyecto.

## Entregables

- [x] Monorepo (pnpm).
- [x] Tauri + React + Rust.
- [x] Backend Fastify.
- [x] Contratos compartidos en JSON Schema con generación de tipos TS y Rust ([ADR-013](../../04-adr/ADR-013-json-schema-contracts.md)); CI comprueba que los tipos generados están al día.
- [x] Configuración TypeScript.
- [x] Linting, formatting y tests.
- [x] CI inicial (`.github/workflows/ci.yml`).

## Estado de verificación (2026-12-08)

| Parte                                                                                          | Verificado                                                                                                            |
| ---------------------------------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------- |
| Node: contratos, lint, format, typecheck, tests, build; gateway arranca y responde a `/health` | ✅ en WSL                                                                                                             |
| Rust: `copilot-desktop`, `copilot-contracts` (typify), clippy, fmt, tests                      | ⏳ pendiente: Rust no está instalado en WSL. Lo verifica la CI en `windows-latest` o una compilación local en Windows |
| `pnpm dev:desktop` abre la ventana                                                             | ⏳ pendiente (Windows)                                                                                                |
| CI en GitHub                                                                                   | ⏳ pendiente: el repo no tiene remoto                                                                                 |

**Regla:** no avanzar al siguiente milestone si falla algún criterio.
