---
title: Estrategia de costes
source: §12
status: proposed
verify_before_use: true
related: [performance-metrics.md, ../01-architecture/cloud-gateway/transcription.md]
---

# Estrategia de costes

Referencia inicial: la tarifa publicada de `gpt-live-transcribe` se indicó en **USD 0,017 por minuto** de audio. **Verificar antes de implementar o presupuestar**: los precios cambian.

## Ejemplo: un solo flujo de audio

| Uso      | Coste estimado |
| -------- | -------------: |
| 1 hora   |       USD 1,02 |
| 20 horas |      USD 20,40 |
| 40 horas |      USD 40,80 |
| 80 horas |      USD 81,60 |

No incluye LLM, gateway, almacenamiento ni impuestos. **Dos flujos procesados por separado pueden duplicar aproximadamente el coste de transcripción.**

## Optimizaciones

- Transcribir ambos canales por separado cuando sea necesario.
- Detectar eco y duplicados.
- Activar/desactivar canales de forma independiente.
- No llamar al LLM por cada fragmento.
- Usar modelos pequeños para detección y respuestas rápidas.
- Reservar los modelos avanzados y los agentes para tareas complejas.
