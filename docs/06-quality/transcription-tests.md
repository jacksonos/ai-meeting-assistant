---
title: Pruebas manuales de transcripción (M3)
status: active
related:
  [../05-plan/milestones/M3-transcription.md, ../04-adr/ADR-017-transcription-engine-design.md]
---

# Pruebas manuales de transcripción (M3)

Guía para verificar en Windows + proveedor ASR real (o gateway local) los criterios de [M3](../05-plan/milestones/M3-transcription.md) que no pueden validarse con dobles sintéticos.

## Preparación

1. En una terminal, arrancar el gateway con credenciales válidas:
   - `OPENAI_API_KEY=sk-... pnpm dev:gateway` (o `TRANSCRIPTION_PROVIDER=fake` para probar solo autenticación + flujo HTTP sin coste).
2. En otra terminal en Windows, arrancar el escritorio:
   - `pnpm install && pnpm dev:desktop`
3. Pulsar **Escuchar** en el overlay y expandir la vista para ver el panel **Transcripción**.

## Checklist

| Caso                              | Qué probar                                                                            | Resultado esperado                                                                                                                  | Estado |
| --------------------------------- | ------------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------- | ------ |
| 1. Autenticación y token temporal | Arrancar captura con gateway activo (y probar con gateway caído o API key incorrecta) | Obtiene token en `POST /v1/transcription/token` y conecta al WebSocket ASR; si falla auth muestra estado `Error` sin bloquear la UI | ⏳     |
| 2. Transcripción incremental      | Hablar por el micrófono y reproducir audio del sistema                                | Aparecen deltas en cursiva y pasan a texto final en el **mismo** elemento sin duplicados                                            | ⏳     |
| 3. Dos fuentes identificables     | Reproducir voz en reunión (sistema) y responder por micrófono con interrupciones      | Cada segmento muestra su insignia (`Sistema` vs `Micrófono`) sin mezclar ni colisionar IDs                                          | ⏳     |
| 4. Bilingüe ES / EN               | En modo `Automático (ES/EN)`, alternar frases en español e inglés                     | Se transcriben ambos idiomas correctamente y se actualiza la etiqueta de idioma                                                     | ⏳     |
| 5. Vocabulario técnico            | Escribir términos propios (p. ej. `Fastify, WASAPI, typify`) y pulsar **Aplicar**     | La sesión reconecta con el nuevo `prompt` y mejora el reconocimiento de los términos                                                | ⏳     |
| 6. Pausa y reanudación            | Pulsar `Ctrl+Alt+P` (pausa) y volver a reanudar                                       | Los streams se detienen al pausar y retoman la misma `sessionId` al reanudar                                                        | ⏳     |
| 7. Recuperación de conexión       | Cortar brevemente la red o reiniciar el Wi‑Fi durante la escucha                      | El canal pasa a `Reconectando (intento N)`, pide un token nuevo y vuelve a `Transcribiendo`                                         | ⏳     |
