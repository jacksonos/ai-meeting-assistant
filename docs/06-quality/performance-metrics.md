---
title: Rendimiento y métricas
source: §11
status: proposed
related: [costs.md, ../01-architecture/cloud-gateway/suggestion-engine.md]
---

# Rendimiento y métricas

Objetivos iniciales de ingeniería, **no garantías**.

| Métrica                   |                                Objetivo |
| ------------------------- | --------------------------------------: |
| Inicio de aplicación      |                                   < 3 s |
| CPU en idle               |                                    < 3% |
| RAM en idle               |                                < 150 MB |
| Detección de pregunta     | < 300 ms tras tener contexto suficiente |
| Primera respuesta visible |                             P95 < 2,5 s |
| Actualización del overlay |                                < 100 ms |
| Reconexión de red         |                                   < 5 s |

## Medir la latencia por fases

```text
Audio Capture → Transcription Latency → Question Detection → LLM Time To First Token → Rendering Latency
```

## Otras métricas

- Coste por minuto de reunión.
- Coste por sugerencia.
- Tokens de entrada y salida.
- Errores de transcripción.
- Tasa de preguntas detectadas correctamente.
- Tasa de sugerencias descartadas.
- Desconexiones y recuperación.
