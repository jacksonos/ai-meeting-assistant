---
title: Stack tecnológico
source: §3
status: proposed
related:
  [
    ../04-adr/ADR-001-tauri-react.md,
    ../04-adr/ADR-002-rust-native-core.md,
    ../04-adr/ADR-003-wasapi-audio.md,
    ../04-adr/ADR-008-sqlite-postgresql.md,
  ]
---

# Stack tecnológico

| Capa                | Tecnología                 | Responsabilidad                |
| ------------------- | -------------------------- | ------------------------------ |
| Desktop shell       | Tauri 2                    | Ciclo de vida de la aplicación |
| Frontend            | React + TypeScript         | Overlay y configuración        |
| Styling             | Tailwind CSS               | Sistema visual                 |
| Native core         | Rust                       | Audio, ventanas y coordinación |
| Windows integration | Win32 API                  | Ventanas, atajos y captura     |
| Audio capture       | WASAPI                     | Loopback + micrófono           |
| Audio processing    | Rust                       | Resampling, buffers y VAD      |
| Transport           | WebSocket seguro           | Audio y eventos en streaming   |
| Cloud gateway       | Node.js + TypeScript       | Orquestación                   |
| HTTP API            | Fastify                    | Endpoints                      |
| Streaming           | WebSocket / SSE            | Transcripciones y respuestas   |
| Cloud database      | PostgreSQL                 | Usuarios y sesiones            |
| Local database      | SQLite                     | Configuración y estado         |
| Local secrets       | Windows Credential Manager | API keys y credenciales        |

## Reglas de implementación

- Rust para el núcleo nativo y la integración con Windows.
- TypeScript para el gateway y los adapters de proveedores.
- React para iterar rápido en la UX.
- **No** introducir Kubernetes, Redis ni microservicios separados en la primera versión.
- **No** usar Python como dependencia obligatoria del producto.
