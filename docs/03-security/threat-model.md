---
title: Modelo de amenazas y cumplimiento
status: active
related:
  [
    security-privacy.md,
    ../04-adr/ADR-010-no-audio-storage.md,
    ../04-adr/ADR-012-direct-asr-ephemeral-token.md,
    ../04-adr/ADR-020-storage-updates-and-release.md,
    ../08-review/open-issues.md,
  ]
---

# Modelo de amenazas (Threat Model)

Documento vivo que cubre los riesgos técnicos y legales de AI Meeting Copilot ([OI-07](../08-review/open-issues.md#oi-07)).

## 1. Activos protegidos

- **Audio de reunión (sistema + micrófono):** efímero en RAM, nunca persistido en disco por defecto ([ADR-010](../04-adr/ADR-010-no-audio-storage.md)).
- **Transcripciones y sugerencias:** en memoria del gateway y del overlay; persistencia local SQLite estrictamente opt-in (`history_enabled = false` por defecto).
- **Credenciales de proveedores (OpenAI / Anthropic):** residen únicamente en el AI Gateway (`EnvCredentialStore`), nunca en el cliente Windows.
- **Tokens efímeros ASR y tokens de sesión HMAC:** de corta duración y alcance limitado.

## 2. Límites de confianza

1. **Escritorio (Windows) ↔ Proveedor ASR (OpenAI Realtime):** TLS (`wss://`) con token efímero (`POST /v1/realtime/client_secrets`). El audio nunca pasa por nuestro gateway ([ADR-012](../04-adr/ADR-012-direct-asr-ephemeral-token.md)).
2. **Escritorio ↔ AI Gateway:** HTTPS/WSS autenticado con token Bearer HMAC-SHA256. Solo intercambia texto (`transcript.*`, `question.*`, `suggestion.*`) y solicitudes de tokens/modelos.
3. **AI Gateway ↔ Proveedores LLM (OpenAI / Anthropic):** HTTPS con claves gestionadas en el servidor.

## 3. Análisis STRIDE resumido

| Amenaza                    | Riesgo                                                | Mitigación actual                                                                             |
| -------------------------- | ----------------------------------------------------- | --------------------------------------------------------------------------------------------- |
| **Spoofing**               | Acceso no autorizado al gateway o `/v1/realtime`      | Tokens HMAC-SHA256 verificados con `timingSafeEqual` en HTTP y upgrade WebSocket (`1008`)     |
| **Tampering**              | Alteración de eventos o instaladores                  | Validación estricta de esquemas JSON (`contracts.schema.json`) y `SHA256SUMS.txt` en releases |
| **Repudiation / Abuse**    | Abuso de emisión de tokens ASR o LLM                  | `SlidingWindowRateLimiter` por sujeto y contadores de consumo en `UsageService`               |
| **Information Disclosure** | Fuga de secretos en logs o captura de pantalla        | `redact` en Fastify, `toJSON()` redactado, `WDA_EXCLUDEFROMCAPTURE` + indicador en UI         |
| **Denial of Service**      | Bloqueo de audio/UI por red lenta o ráfagas           | Colas acotadas _drop-oldest_ en `audio-core` y `realtime_client`; cancelación inmediata       |
| **Elevation of Privilege** | Ejecución remota desde transcripciones (Agent Bridge) | Fast Path únicamente en v1 ([ADR-011](../04-adr/ADR-011-v1-fast-path-only.md))                |

## 4. Cumplimiento legal, consentimiento y retención (OI-07)

- **Consentimiento:** grabar o transcribir voz de terceros puede requerir consentimiento de todas las partes según la jurisdicción. El producto exige acción explícita del usuario (**Escuchar**) y muestra un indicador visible mientras captura ([ADR-016](../04-adr/ADR-016-capture-consent-and-echo.md)).
- **RGPD y retención cero:** antes de uso comercial, contratar acuerdos de procesamiento de datos (DPA) y políticas de _zero data retention_ con OpenAI y Anthropic para evitar entrenamiento con contenido de reuniones.
- **Exclusión de captura (`WDA_EXCLUDEFROMCAPTURE`):** no garantiza invisibilidad frente a capturadoras externas o cámaras físicas; la UI advierte explícitamente esta limitación.
