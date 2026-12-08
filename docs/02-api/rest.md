---
title: REST API inicial
source: §7.2
status: proposed
related: [realtime-events.md, contracts.md, ../01-architecture/cloud-gateway/overview.md]
---

# REST API inicial

| Método | Endpoint                  | Función                                                                                        |
| ------ | ------------------------- | ---------------------------------------------------------------------------------------------- |
| POST   | `/v1/sessions`            | Crear reunión                                                                                  |
| POST   | `/v1/sessions/:id/finish` | Finalizar sesión                                                                               |
| GET    | `/v1/sessions/:id`        | Consultar sesión                                                                               |
| GET    | `/v1/models`              | Modelos disponibles                                                                            |
| POST   | `/v1/transcription/token` | Emitir token temporal para el ASR ([ADR-012](../04-adr/ADR-012-direct-asr-ephemeral-token.md)) |
| GET    | `/v1/agents`              | Agentes disponibles (post-v1)                                                                  |
| POST   | `/v1/suggestions`         | Solicitar respuesta                                                                            |
| POST   | `/v1/agents/tasks`        | Crear tarea de agente (post-v1)                                                                |
| GET    | `/v1/usage`               | Consultar consumo                                                                              |

Autenticación: tokens de sesión de corta duración (ver [security-privacy](../03-security/security-privacy.md)).

Canal realtime: `wss://api.example.com/v1/realtime` → ver [realtime-events.md](realtime-events.md).
