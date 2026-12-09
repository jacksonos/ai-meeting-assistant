---
id: ADR-021
title: Soporte para Google Gemini (Live API + LLM SSE)
status: accepted
date: 2026-12-08
amends: [ADR-017, ADR-018]
resolves: []
related:
  [
    ADR-012-direct-asr-ephemeral-token.md,
    ADR-013-json-schema-contracts.md,
    ADR-017-transcription-engine-design.md,
    ADR-018-ai-gateway-design.md,
  ]
---

# ADR-021: Soporte para Google Gemini (Live API + LLM SSE)

## Estado

accepted (2026-12-08)

## Contexto

Además de OpenAI y Anthropic ([ADR-017](ADR-017-transcription-engine-design.md), [ADR-018](ADR-018-ai-gateway-design.md)), se requiere soporte completo para Google Gemini tanto en transcripción en tiempo real (usando `gemini-4-live` por defecto sobre WebSocket bidireccional) como en generación de sugerencias en streaming (SSE).

## Decisión

1. **Transcripción en directo con Gemini Live API (`BidiGenerateContentConstrained`):**
   - El gateway emite tokens efímeros (`auth_tokens/...`) mediante `POST /{apiVersion}/auth_tokens` (por defecto `v1beta`) autenticado con `x-goog-api-key` y `uses: 1`, `expireTime` y `newSessionExpireTime`, sin exponer la clave maestra al escritorio ([ADR-012](ADR-012-direct-asr-ephemeral-token.md)).
   - El modelo predeterminado de transcripción para Gemini es `gemini-4-live` (configurable vía `GEMINI_TRANSCRIPTION_MODEL`).
   - El adaptador Rust `GeminiLiveAdapter` (`copilot-transcription-core`) se conecta al WebSocket `BidiGenerateContentConstrained` pasando `?access_token=<token>`, envía el mensaje inicial `setup` (`models/<modelo>`, `responseModalities: ["AUDIO"]`, `systemInstruction` de escucha pasiva con idioma/vocabulario y `inputAudioTranscription: {}`), transmite lotes PCM16 LE a 24 kHz declarados como `audio/pcm;rate=24000`, y procesa respuestas JSON tanto en frames `Message::Text` como `Message::Binary` (UTF-8), normalizando parciales y finales sin duplicación.
2. **Despacho multiproveedor en el cliente (`MultiProviderAsrAdapter`):**
   - `copilot-transcription-core` incluye `MultiProviderAsrAdapter`, que selecciona automáticamente `GeminiLiveAdapter` cuando `TranscriptionTokenResponse.provider == "gemini"` y `OpenAiRealtimeAdapter` para `"openai"` / `"fake"`, sin acoplar la app de escritorio a un único proveedor ASR.
3. **Proveedor LLM Gemini en el AI Gateway (`GeminiLlmProvider`):**
   - Implementa `LLMProvider` usando `fetch` nativo sobre `POST /{apiVersion}/models/{model}:streamGenerateContent?alt=sse` con `x-goog-api-key`, ignorando partes de razonamiento (`thought: true`), extrayendo `usageMetadata` y midiendo TTFT.
   - Se registra en `LlmRouter` para los perfiles `ultra_fast` (`gemini-3.8-flash`), `balanced` (`gemini-4-hydrogen`) y `advanced` (`gemini-4-carbon`), en `EnvCredentialStore` (`GEMINI_API_KEY` o respaldo `GOOGLE_API_KEY`) y en `UsageService`.
4. **Contratos compartidos:**
   - `LlmProviderId` incorpora `"gemini"` en `packages/contracts/schemas/contracts.schema.json`.

## Alternativas consideradas

- **Usar únicamente Gemini como LLM sin Live API:** descartado porque se requiere soporte WebSocket Realtime nativo para transcripción con `gemini-4-live`.
- **Reemplazar OpenAI Realtime por Gemini:** descartado para mantener compatibilidad multiproveedor y fallback entre OpenAI, Anthropic y Gemini.

## Consecuencias

- El gateway y la app de escritorio permiten operar íntegramente con `GEMINI_API_KEY`, `TRANSCRIPTION_PROVIDER=gemini` y `LLM_DEFAULT_PROVIDER=gemini`, o combinar proveedores con fallback automático en `LlmRouter`.
- Las tarifas estimadas para modelos Gemini en `UsageService` son referenciales y deben revisarse frente a la lista de precios vigente antes de producción comercial.
