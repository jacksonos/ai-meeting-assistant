---
id: ADR-022
title: Modo opcional Gemini Live completo (transcripción y respuesta del modelo en la sesión Live)
status: accepted
date: 2026-12-09
amends: [ADR-021]
resolves: []
related:
  [
    ADR-012-direct-asr-ephemeral-token.md,
    ADR-017-transcription-engine-design.md,
    ADR-018-ai-gateway-design.md,
    ADR-019-suggestion-and-context-engine.md,
    ../08-review/open-issues.md,
  ]
---

# ADR-022: Modo opcional Gemini Live completo

## Estado

accepted (2026-12-09)

## Contexto

[ADR-021](ADR-021-gemini-provider-support.md) usa Gemini Live solo como ASR. Las sugerencias las genera el LLM router del gateway a partir de la transcripción, con detección de preguntas, tres alternativas y cancelación ([ADR-019](ADR-019-suggestion-and-context-engine.md)). Una sesión Live con respuesta del modelo podría ofrecer una sugerencia más directa y con menos saltos de red, a costa de perder parte del control del flujo clásico.

## Decisión

1. **Flujo clásico sin cambios:** Live como ASR, LLM router del gateway, `QuestionDetector`, tres alternativas y cancelación. Es el modo por defecto y el de respaldo.
2. **Modo "Gemini Live completo" (opcional):**
   - El escritorio mantiene su WebSocket directo a Gemini Live con el token efímero del gateway ([ADR-012](ADR-012-direct-asr-ephemeral-token.md)). No hay cambios en el gateway ni en los esquemas de contratos.
   - La misma sesión devuelve la transcripción de entrada y, además, las respuestas del modelo.
   - El `setup` cambia: `systemInstruction` de asistente que sugiere una respuesta breve cuando la otra parte hace una pregunta y calla en el resto de casos.
   - La salida debe ser **texto** para el overlay: `responseModalities: ["TEXT"]` si el modelo lo soporta. Si no, `AUDIO` con `outputAudioTranscription` y los bytes de audio se **descartan** (ni se reproducen ni se guardan), para evitar eco ([OI-02](../08-review/open-issues.md#oi-02--cancelación-de-eco)) y respetar "no almacenar audio" ([ADR-010](ADR-010-no-audio-storage.md)).
   - Las respuestas del modelo (`serverContent.modelTurn` con partes de texto o `outputTranscription`; cierre en `turnComplete`) se mapean en Rust a los eventos existentes `suggestion.started`, `suggestion.delta` y `suggestion.completed` con **una sola alternativa**. El overlay no necesita tipos de evento nuevos.
   - En este modo no se usan `QuestionDetector` ni el formato de tres alternativas. El texto de la transcripción sigue llegando al gateway para el motor clásico.
3. **Activación:** variable de entorno `COPILOT_GEMINI_LIVE=1` (desarrollo) más un interruptor en los ajustes del escritorio. Desactivado por defecto. Solo tiene efecto si el proveedor de transcripción es `gemini`.
4. **Sesión:** los límites de duración y `goAway` reutilizan la lógica de reconexión existente.

## Alternativas consideradas

- **Generar sugerencias solo con el LLM router (flujo clásico único):** es el modo por defecto; se mantiene como respaldo y no se descarta.
- **Pasar la respuesta del modelo por el gateway:** añadiría un salto de red y acoplaría el modo a la lógica del gateway. Se deja como pregunta abierta (ver consecuencias).
- **Reproducir el audio de respuesta:** descartado por eco y por la política de no almacenar audio.

## Consecuencias

- En este modo se pierden las tres alternativas, la detección de preguntas y la cancelación fina de ADR-019.
- No está verificado que `gemini-4-live` acepte `responseModalities: ["TEXT"]`. Hay que confirmarlo en la primera prueba real; si no lo acepta, se usa el fallback de audio descartado.
- Coste y latencia de este modo no están medidos. Ver [OI-14](../08-review/open-issues.md#oi-14--datos-sin-verificar).
- Pregunta abierta: si más adelante el gateway debe poder restringir el modo mediante el token efímero (por ejemplo, desactivar Live completo por plan o proveedor). Esta decisión no la cubre.
