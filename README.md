# AI Meeting Copilot

Copiloto de reuniones para Windows 11 y Linux (Ubuntu con GNOME): escucha el audio del sistema y el micrófono, transcribe en streaming y sugiere respuestas en un overlay flotante.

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
- O **Ubuntu con GNOME** con Rust estable y estas librerías:

  ```bash
  sudo apt install build-essential curl wget file pkg-config libwebkit2gtk-4.1-dev libssl-dev \
    libxdo-dev libayatana-appindicator3-dev librsvg2-dev libpulse-dev pulseaudio-utils
  ```

## Linux

- **El overlay se ve al compartir la pantalla completa**, salvo que instales la extensión de GNOME 50: Expandir → Privacidad → "Instalar extensión de GNOME", y después cierra la sesión y vuelve a entrar ([ADR-023](docs/04-adr/ADR-023-gnome-capture-exclusion.md)).
- En Wayland, los atajos globales se activan desde Expandir → Atajos → "Configurar atajos en GNOME".
- `pnpm dev:desktop` usa el audio real. Para simularlo: `COPILOT_AUDIO_BACKEND=synthetic COPILOT_TRANSCRIPTION_BACKEND=synthetic pnpm dev:desktop`.
- `apps/desktop/scripts/test-linux-audio.sh` prueba la captura con dispositivos virtuales.
- `apps/desktop/scripts/test-linux-capture.sh` comprueba, en un GNOME aislado, que el overlay no sale al compartir pantalla.

Detalles y límites: [ADR-022](docs/04-adr/ADR-022-linux-support.md).

## Comandos

| Comando                                                                     | Qué hace                                                                              |
| --------------------------------------------------------------------------- | ------------------------------------------------------------------------------------- |
| `pnpm install`                                                              | Instala dependencias                                                                  |
| `pnpm dev:gateway`                                                          | Gateway en `http://127.0.0.1:8080` (`GET /health`)                                    |
| `pnpm dev:desktop`                                                          | App de escritorio (Windows y Linux)                                                   |
| `pnpm contracts:generate`                                                   | Regenera los tipos TS desde el esquema                                                |
| `pnpm lint` · `pnpm format` · `pnpm typecheck` · `pnpm test` · `pnpm build` | Calidad y build del lado Node                                                         |
| `cargo fmt --all` · `cargo clippy --workspace` · `cargo test --workspace`   | Calidad y tests del lado Rust (necesita `pnpm --filter @copilot/desktop build` antes) |

## Variables del gateway

| Variable    | Por defecto |
| ----------- | ----------- |
| `HOST`      | `127.0.0.1` |
| `PORT`      | `8080`      |
| `LOG_LEVEL` | `info`      |
