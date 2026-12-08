---
title: Modelo de datos
source: §9
status: proposed
related: [../04-adr/ADR-008-sqlite-postgresql.md, ../03-security/security-privacy.md]
---

# Modelo de datos

- **Cloud:** PostgreSQL (usuarios, sesiones, historial opcional).
- **Local:** SQLite (configuración y estado).

## Entidades (PostgreSQL)

| Tabla                  | Campos                                          |
| ---------------------- | ----------------------------------------------- |
| `users`                | id, email, preferences, created_at              |
| `sessions`             | id, user_id, started_at, ended_at, status       |
| `transcript_segments`  | id, session_id, source, text, timestamp, status |
| `suggestions`          | id, session_id, question_id, content, model_id  |
| `agent_tasks`          | id, session_id, agent_id, status, result        |
| `user_knowledge`       | id, user_id, category, content, updated_at      |
| `model_configurations` | id, user_id, provider, model, profile           |

## Reglas

- Transcripciones, sugerencias e historial son **opcionales** y sujetos a las preferencias de retención.
- El contexto activo de una reunión vive en memoria del gateway. **No** escribir cada token en PostgreSQL.
- Redis no es necesario en el primer despliegue.

> Huecos detectados (tabla `questions`, `usage`, organizaciones, reparto SQLite/PostgreSQL): ver [open-issues](../08-review/open-issues.md).
