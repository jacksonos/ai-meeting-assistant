---
title: Suggestion Engine y Fast Path
source: §4.5, §6.1
status: proposed
related:
  [
    context-engine.md,
    ../../02-api/contracts.md,
    ../../04-adr/ADR-006-fast-path-agent-path.md,
    ../../05-plan/milestones/M4-suggestion-engine.md,
  ]
---

# Suggestion Engine

**No** se llama al LLM por cada fragmento de transcripción. Se detectan oportunidades de respuesta y se genera solo con contexto suficiente.

```text
Transcript Event
      |
      v
Question / Intent Detector
      |
      v
Context Builder
      |
      v
LLM Router
      |
      v
Response Generator
      |
      v
Suggestion Ranking
      |
      v
Desktop Overlay
```

## Funciones necesarias

- Detección de preguntas e intervenciones relevantes.
- Debounce y deduplicación.
- Identificador de pregunta.
- Cancelación de generaciones obsoletas.
- Streaming de respuesta.
- Priorización de preguntas directas.
- Solicitud manual de respuesta mediante atajo.
- Hasta tres alternativas de respuesta.

## Perfiles de respuesta

Técnica · Ejecutiva · Breve y natural · Explicativa · Español o inglés.

---

# Fast Path (§6.1)

Respuestas rápidas mediante llamadas directas a APIs de modelos. **Sin** agentes, herramientas ni ejecución de comandos.

```text
Question
   |
   v
Context Builder
   |
   v
Model Router
   |
   +-- Claude API
   +-- OpenAI API
   +-- Gemini API
   |
   v
Streaming Suggestion
```

Contrato: `LLMProvider` → ver [contracts](../../02-api/contracts.md#llmprovider).

## Perfiles de selección de modelo

| Perfil     | Uso                       |
| ---------- | ------------------------- |
| Ultra Fast | Modelo pequeño y rápido   |
| Balanced   | Modelo general            |
| Advanced   | Modelo de razonamiento    |
| Custom     | Proveedor y modelo manual |

**Regla:** los identificadores concretos de modelos se configuran (`model_configurations`), nunca se acoplan al código.
