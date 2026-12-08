# AI Meeting Copilot

Copiloto de reuniones para Windows 11: escucha el audio del sistema y el micrófono, transcribe en streaming y sugiere respuestas en un overlay flotante.

Estado: **M0, Architecture Foundation**. Documentación completa en [`docs/`](docs/README.md).

## Estructura

```text
apps/desktop      Tauri 2 + React (UI) y Rust (src-tauri: audio, ventanas, atajos, transcripción)
apps/gateway      Node.js + Fastify (AI Gateway)
packages/contracts JSON Schema → tipos TS (generados) y Rust (typify)
docs/             Arquitectura, ADRs, plan y revisión
```

## Requisitos

- Node.js ≥ 24 y pnpm 12.
- Para la app de escritorio: **Windows** con Rust estable y los [prerrequisitos de Tauri](https://tauri.app/start/prerequisites/) (WebView2, MSVC Build Tools).

## Comandos

| Comando                                                                     | Qué hace                                                                              |
| --------------------------------------------------------------------------- | ------------------------------------------------------------------------------------- |
| `pnpm install`                                                              | Instala dependencias                                                                  |
| `pnpm dev:gateway`                                                          | Gateway en `http://127.0.0.1:8080` (`GET /health`)                                    |
| `pnpm dev:desktop`                                                          | App de escritorio (en Windows)                                                        |
| `pnpm contracts:generate`                                                   | Regenera los tipos TS desde el esquema                                                |
| `pnpm lint` · `pnpm format` · `pnpm typecheck` · `pnpm test` · `pnpm build` | Calidad y build del lado Node                                                         |
| `cargo fmt --all` · `cargo clippy --workspace` · `cargo test --workspace`   | Calidad y tests del lado Rust (necesita `pnpm --filter @copilot/desktop build` antes) |

## Variables del gateway

| Variable    | Por defecto |
| ----------- | ----------- |
| `HOST`      | `127.0.0.1` |
| `PORT`      | `8080`      |
| `LOG_LEVEL` | `info`      |
