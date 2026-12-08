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

## Cómo medir CPU y RAM en idle (M1)

Script: [`apps/desktop/scripts/measure-resources.ps1`](../../apps/desktop/scripts/measure-resources.ps1). Suma el proceso principal y sus procesos WebView2 hijos, que en Tauri son la mayor parte de la memoria.

```powershell
pnpm dev:desktop                      # terminal 1; esperar a que aparezca el overlay
.\apps\desktop\scripts\measure-resources.ps1 -DurationSeconds 120    # terminal 2
```

- Medir una build de release (`pnpm --filter @copilot/desktop tauri build`), no solo `dev`: en desarrollo hay más procesos (Vite, recarga en caliente).
- En la build instalada el ejecutable puede llamarse distinto; usar `-ProcessName`.
- RAM objetivo: memoria **privada** total del árbol (`PrivateMB`). El working set incluye memoria compartida con otras apps WebView2.

| Fecha | Build | CPU media / máx | Privada media / máx | Cumple |
| ----- | ----- | --------------- | ------------------- | ------ |
| —     | —     | —               | —                   | —      |
