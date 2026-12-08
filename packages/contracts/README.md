# @copilot/contracts

Fuente única de los contratos compartidos entre escritorio (Rust + React) y gateway ([ADR-013](../../docs/04-adr/ADR-013-json-schema-contracts.md)).

| Qué                        | Dónde                               | Cómo se genera                                                                                                                    |
| -------------------------- | ----------------------------------- | --------------------------------------------------------------------------------------------------------------------------------- |
| Esquema (fuente de verdad) | `schemas/contracts.schema.json`     | Se edita a mano (JSON Schema draft-07)                                                                                            |
| Tipos TypeScript           | `src/generated/contracts.ts`        | `pnpm contracts:generate` ([json-schema-to-typescript](https://github.com/bcherny/json-schema-to-typescript)); se versiona en git |
| Tipos Rust                 | crate `rust/` (`copilot-contracts`) | Al compilar, con `typify::import_types!`; no se versiona                                                                          |

## Cambiar un contrato

1. Editar `schemas/contracts.schema.json`.
2. `pnpm contracts:generate`.
3. `pnpm test` y `cargo test -p copilot-contracts`.

CI falla si los tipos TS generados no coinciden con el esquema (`pnpm contracts:check`).

## Reglas

- Solo **mensajes y datos** van en el esquema. Las interfaces de comportamiento (`LLMProvider`, `AgentAdapter`) se escriben como código.
- Los eventos realtime usan uniones discriminadas por `type` (`oneOf` + `const`).
- No editar `src/generated/` a mano.
