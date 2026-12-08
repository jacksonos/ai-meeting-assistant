# AI Meeting Copilot

Monorepo pnpm + Cargo workspace. Milestone actual: **M0** (`docs/05-plan/milestones/M0-architecture-foundation.md`).

- Índice y mapa de la documentación: @docs/README.md
- Reglas obligatorias para agentes: @docs/07-process/agent-rules.md
- Riesgos y problemas abiertos: `docs/08-review/open-issues.md`; leerlo antes de planificar o escribir un ADR.
- `docs/_source/` es el documento original: solo lectura.

## Comandos

- Node: `pnpm lint`, `pnpm typecheck`, `pnpm test`, `pnpm build`, `pnpm format:check`.
- Contratos: editar `packages/contracts/schemas/contracts.schema.json` y después `pnpm contracts:generate`. Nunca editar `src/generated/`.
- Rust (en WSL solo compila `copilot-contracts`; `copilot-desktop` se compila en Windows o en CI; cargo está en `~/.cargo/bin`): `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`. Antes hay que compilar el frontend: `pnpm --filter @copilot/desktop build`.

## Convenciones

- El gateway usa TypeScript nativo de Node (type stripping): imports relativos con extensión `.ts` y solo sintaxis borrable (`erasableSyntaxOnly`).
- Commits: Conventional Commits, en inglés.
