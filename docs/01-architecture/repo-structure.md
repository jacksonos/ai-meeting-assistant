---
title: Estructura del repositorio
source: §14
status: proposed
related: [tech-stack.md, cloud-gateway/overview.md]
---

# Estructura del repositorio (monorepo pnpm)

```text
meeting-copilot/
├── apps/
│   ├── desktop/
│   │   ├── src/
│   │   │   ├── components/
│   │   │   ├── features/
│   │   │   │   ├── overlay/
│   │   │   │   ├── meeting/
│   │   │   │   ├── transcription/
│   │   │   │   ├── suggestions/
│   │   │   │   └── settings/
│   │   │   └── stores/
│   │   └── src-tauri/
│   │       └── src/
│   │           ├── audio/
│   │           ├── transcription/   (cliente ASR directo, ADR-012)
│   │           ├── windows/
│   │           ├── hotkeys/
│   │           ├── commands/
│   │           └── main.rs
│   └── gateway/
│       └── src/
│           ├── modules/
│           ├── providers/
│           └── infrastructure/
├── packages/
│   ├── contracts/           (JSON Schema + tipos generados TS/Rust, ADR-013)
│   ├── agent-protocol/      (post-v1, ADR-011)
│   └── ui/
├── docs/
│   ├── architecture/
│   ├── adr/
│   ├── api/
│   └── threat-model.md
├── infrastructure/
└── pnpm-workspace.yaml
```

## Mapeo carpeta → doc

| Carpeta                                           | Doc                                                              |
| ------------------------------------------------- | ---------------------------------------------------------------- |
| `apps/desktop/src-tauri/src/audio/`               | [desktop/audio-engine.md](desktop/audio-engine.md)               |
| `apps/desktop/src-tauri/src/transcription/`       | [cloud-gateway/transcription.md](cloud-gateway/transcription.md) |
| `apps/desktop/src-tauri/src/windows/`, `hotkeys/` | [desktop/overlay-windows.md](desktop/overlay-windows.md)         |
| `apps/gateway/`                                   | [cloud-gateway/overview.md](cloud-gateway/overview.md)           |
| `packages/contracts/`                             | [../02-api/contracts.md](../02-api/contracts.md)                 |
| `packages/agent-protocol/`                        | [cloud-gateway/agents.md](cloud-gateway/agents.md)               |

> Nota: la carpeta `docs/` actual usa una estructura numerada (ver [README](../README.md)) en lugar de `architecture/ adr/ api/` propuesta aquí.
