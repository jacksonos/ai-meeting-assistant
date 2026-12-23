---
title: Overlay e integración con Windows
source: §5
status: proposed
related:
  [
    ../../04-adr/ADR-009-win32-capture-exclusion.md,
    ../../04-adr/ADR-014-global-hotkeys.md,
    ../../05-plan/milestones/M1-desktop-overlay.md,
  ]
---

# Overlay e integración con Windows

> En Linux cambian la colocación de la ventana y los atajos, ver [ADR-022](../../04-adr/ADR-022-linux-support.md). La exclusión de captura necesita una extensión opcional de GNOME: ver [ADR-023](../../04-adr/ADR-023-gnome-capture-exclusion.md).

## Estados visuales

| Estado   | Comportamiento                           |
| -------- | ---------------------------------------- |
| Compact  | Indicador de escucha y última sugerencia |
| Expanded | Transcripción y respuestas alternativas  |
| Hidden   | Ventana oculta                           |

## Exclusión de capturas

API Win32: `SetWindowDisplayAffinity(HWND, WDA_EXCLUDEFROMCAPTURE)`.

- Disponible desde Windows 10 versión 2004.
- Su efecto depende del mecanismo de captura; **no** garantiza invisibilidad universal ni funciona como DRM.

Mecanismos complementarios:

1. Exclusión nativa de captura.
2. Atajo para ocultar instantáneamente.
3. Modo privado con ocultación manual o bajo control del usuario.

**Restricción:** no prometer que la ventana será invisible en todos los métodos de grabación, captura o transmisión. Probar plataformas y mecanismos concretos y documentar resultados.

## Atajos iniciales

Definidos en [ADR-014](../../04-adr/ADR-014-global-hotkeys.md) (sustituye la tabla del plan original):

| Atajo              | Acción                          | Alcance                      |
| ------------------ | ------------------------------- | ---------------------------- |
| Ctrl + Alt + Space | Mostrar / ocultar               | Global                       |
| Ctrl + Alt + P     | Pausar / reanudar audio         | Global                       |
| Ctrl + Alt + Enter | Solicitar nueva respuesta       | Global                       |
| Ctrl + Alt + G     | Modo Agent (reservado, post-v1) | Global                       |
| Esc                | Cerrar vista expandida          | Solo con el overlay enfocado |

Los atajos deben ser configurables y detectar conflictos con otras aplicaciones.

> Pendiente: probar `Ctrl+Alt` frente a `AltGr` con teclado español (ver ADR-014).

## Implementación (M1)

| Pieza                                                  | Dónde                                       |
| ------------------------------------------------------ | ------------------------------------------- |
| Modos, tamaño y posición (anclada arriba a la derecha) | `src-tauri/src/windows/mod.rs`, `layout.rs` |
| Exclusión de captura                                   | `src-tauri/src/windows/capture.rs`          |
| Estado único y eventos a la UI (`overlay://status`)    | `src-tauri/src/overlay.rs`                  |
| Atajos globales y eventos (`overlay://hotkey`)         | `src-tauri/src/hotkeys/mod.rs`              |
| UI                                                     | `src/overlay/`                              |

Comportamiento:

- La ventana se crea **oculta**. La exclusión de captura se aplica **antes** de mostrarla por primera vez, para que nunca aparezca sin protección.
- Tamaños lógicos: compacto 360×96, expandido 420×520. Al expandir, se mantiene fijo el borde derecho.
- Si la exclusión falla, el badge muestra "Exclusión no aplicada" y el error. Se puede desactivar desde Expandir → Privacidad.
- Si un atajo no se puede registrar (otra app lo tiene), la UI lo muestra en rojo. No falla en silencio.
- La ventana sigue en la barra de tareas: si los atajos fallan, es la forma de recuperarla. Se revisará al añadir un icono de bandeja.
- `Ctrl+Alt+P` y `Ctrl+Alt+Enter` solo actualizan la UI hasta M2 y M4.

Pendiente de validar en Windows:

- Si mostrar el overlay con un atajo **le quita el foco** a la app de la reunión. Si ocurre, mostrarlo sin activarlo (`SW_SHOWNOACTIVATE` / `WS_EX_NOACTIVATE`).
- Transparencia y esquinas redondeadas con WebView2 en distintas GPUs y escalados (100 %, 125 %, 150 %).
