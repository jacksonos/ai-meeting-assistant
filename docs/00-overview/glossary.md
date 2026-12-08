---
title: Glosario
source: derivado de todo el documento
status: reference
---

# Glosario

| Término                        | Significado                                                                                                                                                                   |
| ------------------------------ | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| **Overlay**                    | Ventana flotante, transparente y always-on-top que muestra estado, transcripción y sugerencias. Ver [overlay-windows](../01-architecture/desktop/overlay-windows.md).         |
| **Fast Path**                  | Generación de respuestas rápidas por llamada directa a APIs LLM, sin agentes ni herramientas. Ver [suggestion-engine](../01-architecture/cloud-gateway/suggestion-engine.md). |
| **Agent Path**                 | Delegación de tareas complejas (repos, docs, código) a agentes. Ver [agents](../01-architecture/cloud-gateway/agents.md).                                                     |
| **Local Agent Bridge**         | Componente en Windows que ejecuta agentes localmente y se conecta de forma saliente al gateway.                                                                               |
| **AI Gateway / Cloud Gateway** | Backend Node.js + Fastify que coordina transcripción, contexto, sugerencias, modelos y agentes.                                                                               |
| **ASR**                        | Automatic Speech Recognition: proveedor de transcripción.                                                                                                                     |
| **WASAPI Loopback**            | Captura del audio que reproduce el dispositivo de salida (la reunión).                                                                                                        |
| **VAD**                        | Voice Activity Detection, local.                                                                                                                                              |
| **Working Memory**             | Últimos 30–90 s, pregunta actual, hablante y contexto inmediato.                                                                                                              |
| **Session Memory**             | Resumen acumulado de la reunión: decisiones, temas, preguntas pendientes, compromisos.                                                                                        |
| **User Knowledge**             | Perfil profesional, preferencias, proyectos y documentación autorizada del usuario.                                                                                           |
| **`WDA_EXCLUDEFROMCAPTURE`**   | Flag Win32 de `SetWindowDisplayAffinity` que excluye una ventana de capturas compatibles.                                                                                     |
| **Source**                     | Origen de un segmento: `system` (participantes remotos) o `microphone` (usuario).                                                                                             |
| **Segment status**             | `partial` (provisional, se actualiza por id) o `final`.                                                                                                                       |
| **Perfiles de modelo**         | Ultra Fast, Balanced, Advanced, Custom.                                                                                                                                       |
| **Perfiles de respuesta**      | Técnica, Ejecutiva, Breve y natural, Explicativa; español o inglés.                                                                                                           |
