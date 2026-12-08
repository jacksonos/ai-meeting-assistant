---
title: Pruebas manuales del motor de audio
source: M2
status: pending
related:
  [
    ../05-plan/milestones/M2-audio-engine.md,
    ../04-adr/ADR-015-audio-engine-design.md,
    ../04-adr/ADR-016-capture-consent-and-echo.md,
    performance-metrics.md,
  ]
---

# Pruebas manuales del motor de audio

Las pruebas de dispositivos reales (WASAPI, Bluetooth, eco, CPU) no se ejecutan en CI: los runners no tienen dispositivos de audio. Esta página es la checklist manual de M2. Ver [M2](../05-plan/milestones/M2-audio-engine.md) y [ADR-016](../04-adr/ADR-016-capture-consent-and-echo.md).

## Preparación

1. Windows 11 con altavoces, auriculares, micrófono USB y, si es posible, auriculares Bluetooth.
2. `pnpm install` y `pnpm dev:desktop` desde la raíz del repo (el script activa la feature `synthetic-audio`).
3. Ejecución sin dispositivos (solo para comprobar la UI, no WASAPI): `COPILOT_AUDIO_BACKEND=synthetic` en una build de depuración con la feature `synthetic-audio`.
4. Abrir el Configuración de Windows (Sistema → Sonido) y el indicador de micrófono de la barra de tareas para observar la captura.

## Resultados

| Caso                               | Pasos                                                                                                                   | Esperado                                                                                                      | Resultado | Notas |
| ---------------------------------- | ----------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------- | --------- | ----- |
| Al abrir la app no se captura nada | Abrir la app y esperar 10 s sin pulsar nada                                                                             | Indicador de micrófono de Windows apagado; sin niveles                                                        | —         |       |
| Escuchar mueve los niveles         | Pulsar "Escuchar"; reproducir un vídeo; hablar por el micrófono                                                         | Niveles de Sistema y Micrófono se mueven con audio real                                                       | —         |       |
| Ctrl+Alt+P pausa                   | Escuchando, pulsar Ctrl+Alt+P; después pulsarlo de nuevo                                                                | Indicador de micrófono apagado en < 1 s al pausar; al reanudar vuelve a capturar                              | —         |       |
| Ctrl+Alt+P en inactivo             | Con la app en Idle, pulsar Ctrl+Alt+P                                                                                   | No inicia la captura; indicador apagado                                                                       | —         |       |
| Detener                            | Escuchando, pulsar "Detener"                                                                                            | Vuelve a Idle; los medidores bajan a cero                                                                     | —         |       |
| Cambio de salida predeterminada    | Escuchando, cambiar el dispositivo de salida predeterminado en Configuración de Windows                                 | El canal Sistema sigue al nuevo dispositivo; sin silencio prolongado                                          | —         |       |
| Auriculares Bluetooth              | Escuchando, desconectar y reconectar los auriculares BT (incluido el cambio a manos libres al abrir el micrófono)       | Ambos canales se recuperan o pasan a reconexión; sin bloqueo de la interfaz; vuelven a capturar al reconectar | —         |       |
| Micrófono USB elegido              | Elegir el micrófono USB en la UI; escuchando, desenchufarlo; después reconectarlo                                       | Pasa a "(respaldo)" con el predeterminado; al reconectar vuelve al elegido                                    | —         |       |
| Eco en reunión                     | Teams o Meet con altavoces, hablar con un participante (o reproducir voz); repetir con auriculares                      | Con altavoces aparece "Posible eco: usa auriculares"; con auriculares no aparece                              | —         |       |
| Modo comunicaciones                | Activar el modo comunicaciones; escuchar música en otra app                                                             | Anotar si se aplica procesamiento de voz y si baja el volumen de otras apps (ducking)                         | —         |       |
| Dispositivo de "Comunicaciones"    | Configurar en Windows un dispositivo de comunicaciones distinto del predeterminado; sacar audio por él desde la reunión | Anotar comportamiento. Riesgo conocido: canal Sistema en silencio                                             | —         |       |
| CPU/RAM en idle                    | Con la app en Idle, ejecutar `apps/desktop/scripts/measure-resources.ps1`                                               | CPU < 3 % (ver [performance-metrics](performance-metrics.md))                                                 | —         |       |
| CPU/RAM en escucha                 | Escuchando con ambos canales activos, ejecutar `apps/desktop/scripts/measure-resources.ps1`                             | Anotar valores (sin objetivo fijo en v1)                                                                      | —         |       |

## Entorno de prueba

Windows build: `—` · Dispositivos (salida / micrófono / BT): `—` · Fecha: `—` · Tester: `—`

## Limitaciones conocidas

- **Sin cancelación de eco en v1** ([ADR-016](../04-adr/ADR-016-capture-consent-and-echo.md)). Solo se avisa con "Posible eco: usa auriculares".
- Solo se siguen los cambios del dispositivo predeterminado de rol "consola". Si la app de reunión usa el dispositivo de comunicaciones y es distinto, elegirlo manualmente.
- El estado nativo no informa de la selección del usuario (solo del dispositivo activo). La UI la recuerda localmente y no persiste entre reinicios (persistencia en M7).
- Los runners de CI no tienen dispositivos de audio: todo lo anterior es manual.
