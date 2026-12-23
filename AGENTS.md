# AGENTS.md

Vendor-neutral context for AI coding agents working on AI Meeting Copilot.
Keep it short and factual: only what an agent cannot infer from the code.

## Project

- **Name:** AI Meeting Copilot: Windows 11 and Linux (Ubuntu + GNOME) desktop app that listens to meetings and suggests replies in a floating overlay.
- **Stack:** pnpm monorepo + Cargo workspace.
  - `apps/desktop`: Tauri 2 + React 19 + TypeScript + Tailwind 4 (UI); Rust in `src-tauri` (Win32/WASAPI on Windows, PulseAudio API/GTK on Linux, hotkeys).
  - `apps/gateway`: Node.js (native TS type stripping) + Fastify 5.
  - `packages/contracts`: JSON Schema → generated TS types (committed) and Rust types (`typify`, at compile time).
- **Docs:** `docs/README.md` (architecture, ADRs, milestones). Current milestone and order: `docs/05-plan/roadmap.md`.

## Commands

Run from the repo root.

| Purpose                         | Command                                                                                                                                                                                                                                                                                                    |
| ------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Install deps                    | `pnpm install`                                                                                                                                                                                                                                                                                             |
| Test                            | `pnpm test`                                                                                                                                                                                                                                                                                                |
| Lint                            | `pnpm lint && pnpm format:check`                                                                                                                                                                                                                                                                           |
| Typecheck                       | `pnpm typecheck && pnpm contracts:check`                                                                                                                                                                                                                                                                   |
| Build                           | `pnpm build`                                                                                                                                                                                                                                                                                               |
| Rust test/lint (core crates)    | `cargo fmt --all --check && cargo clippy -p copilot-contracts -p copilot-audio-core -p copilot-transcription-core -p copilot-storage --all-targets --all-features -- -D warnings && cargo test -p copilot-contracts -p copilot-audio-core -p copilot-transcription-core -p copilot-storage --all-features` |
| Rust test/lint (full workspace) | `pnpm --filter @copilot/desktop build && cargo fmt --all --check && cargo clippy --workspace --all-targets --all-features -- -D warnings && cargo test --workspace --all-features`                                                                                                                         |

> Agents rely on these rows (`test-runner` runs them as listed). Mark unknown ones `_TBD_`; never guess.

- `copilot-desktop` (Tauri) builds on Windows and on Linux with the system libraries listed in `README.md`. `cfg(windows)` code only compiles in CI (`.github/workflows/ci.yml`, job `rust` on `windows-latest`), which is the source of truth for it. Live Linux audio test: `apps/desktop/scripts/test-linux-audio.sh` (private server, virtual devices). On WSL, cargo is in `~/.cargo/bin`.
- Regenerate contract types after editing `packages/contracts/schemas/contracts.schema.json`: `pnpm contracts:generate`. Never edit `packages/contracts/src/generated/` by hand.
- Run the gateway locally: `pnpm dev:gateway` (`GET http://127.0.0.1:8080/health`).

## Conventions

- Commits: Conventional Commits (`feat:`, `fix:`, `chore:`, `docs:`, `refactor:`, `test:`), in English. No AI co-author trailers or attribution.
- Never commit secrets (`.env*`, credentials).
- Small, focused changes: one task ≈ one commit. Work on a branch, not `main`.
- Architecture decisions live in `docs/04-adr/`; changing one needs a new ADR (`docs/07-process/agent-rules.md`).
- Gateway TS: relative imports use the `.ts` extension, and only erasable syntax (`erasableSyntaxOnly`): no enums, namespaces or parameter properties.
- Desktop: native-side state lives in Rust (`src-tauri/src/overlay.rs`); the UI talks to it only via `src/overlay/bridge.ts`.
- Docs and user-facing UI text are in Spanish; code, comments and commit messages in English.
