---
title: Pruebas en Linux
status: pending
related: [../04-adr/ADR-022-linux-support.md, audio-tests.md, release-checklist.md]
---

# Pruebas en Linux

Decisiones y límites: [ADR-022](../04-adr/ADR-022-linux-support.md).

## Automáticas

| Qué                                                              | Cómo                                                              |
| ---------------------------------------------------------------- | ----------------------------------------------------------------- |
| Lógica, atajos de GNOME (con ajustes simulados) y dispositivos   | `cargo test --workspace --all-features`                           |
| Captura real de los dos canales, cambio y pérdida de dispositivo | `apps/desktop/scripts/test-linux-audio.sh [pipewire\|pulseaudio]` |
| El overlay no sale al compartir el monitor (GNOME 50 y GPU)      | `apps/desktop/scripts/test-linux-capture.sh [binario]`            |

El de audio levanta un servidor de audio privado con dispositivos virtuales: no toca el servidor ni el micrófono del usuario. CI lo ejecuta con PulseAudio.

## Manuales

Marcar el resultado al probar con hardware y reuniones reales.

| Caso                        | Pasos                                                                          | Esperado                                                          | Resultado |
| --------------------------- | ------------------------------------------------------------------------------ | ----------------------------------------------------------------- | --------- |
| Al abrir no se captura nada | Abrir la app y esperar 10 s                                                    | El indicador de micrófono de GNOME no aparece                     | —         |
| Escuchar mueve los niveles  | Pulsar "Escuchar", reproducir un vídeo y hablar                                | Se mueven los dos niveles                                         | —         |
| Auriculares Bluetooth       | Escuchando, desconectarlos y volver a conectarlos                              | Los dos canales se recuperan                                      | —         |
| Atajos en Wayland           | Expandir → Atajos → Configurar; usarlos con otra ventana en primer plano       | Funcionan los tres; "Quitar" los elimina y conserva los demás     | —         |
| Teclado español             | Usar los atajos con `Ctrl+Alt` y escribir caracteres con `AltGr`               | No interfieren                                                    | —         |
| Encima de la reunión        | Reunión en Teams, Meet o Zoom a pantalla completa                              | El overlay sigue visible                                          | —         |
| Foco                        | Mostrar el overlay con el atajo mientras se escribe en otra app                | Anotar si quita el foco (en la sesión de prueba lo recibe)        | —         |
| Pantalla compartida         | Compartir la pantalla completa y después una sola ventana                      | Con la extensión no aparece; sin ella, visible solo en la primera | —         |
| Parpadeo y monitores        | Con la extensión y dos pantallas (también tras Super+P), abrir y cerrar la app | Anotar si parpadea; la disposición no cambia                      | —         |
| Varias pantallas y escalado | 100 %, 125 % y 200 %; pantalla secundaria                                      | Arriba a la derecha y sin desplazarse al expandir y contraer      | —         |
| Paquetes                    | Instalar el `.deb`; ejecutar el AppImage                                       | La app arranca y los atajos apuntan a la ruta correcta            | —         |
