---
id: ADR-022
title: Soporte para Linux (Ubuntu con GNOME)
status: accepted
date: 2026-12-22
amends: [ADR-003, ADR-009, ADR-014, ADR-015, ADR-020]
resolves: []
related:
  [
    ADR-009-win32-capture-exclusion.md,
    ADR-014-global-hotkeys.md,
    ADR-015-audio-engine-design.md,
    ADR-016-capture-consent-and-echo.md,
    ../06-quality/linux-tests.md,
  ]
---

# ADR-022: Soporte para Linux (Ubuntu con GNOME)

## Estado

accepted (2026-12-22)

## Contexto

La app de escritorio solo funcionaba en Windows. El motor de audio, la transcripción y el almacenamiento ya eran independientes de la plataforma ([ADR-015](ADR-015-audio-engine-design.md)); faltaban la captura, la ventana, los atajos y los instaladores.

En Wayland, una aplicación no puede colocar su ventana, mantenerla encima de las demás ni registrar atajos globales. Tampoco existe un equivalente de `WDA_EXCLUDEFROMCAPTURE`.

## Decisión

1. **Alcance:** Ubuntu con GNOME, en Wayland o X11. Otras distribuciones y escritorios pueden funcionar, sin garantía.
2. **Audio con la API de PulseAudio** (`libpulse-binding`, `src-tauri/src/audio/pulse_backend.rs`). PipeWire la implementa (`pipewire-pulse`), así que un solo backend cubre ambos servidores. El audio del sistema se graba del _monitor_ de la salida; el micrófono, de su fuente. Cada flujo tiene su hilo y su conexión, y no sigue a otro dispositivo por su cuenta: los cambios los decide el supervisor.
3. **Ventana con XWayland:** la app fija `GDK_BACKEND=x11` al arrancar, salvo que el usuario ya lo haya definido. La posición se gestiona con GTK (`windows/gtk_overlay.rs`).
4. **Atajos en Wayland gestionados por GNOME:** GNOME ejecuta la app con `--action=<acción>` y la instancia abierta recibe la orden por D-Bus (`tauri-plugin-single-instance`, solo en Linux). Se crean **solo si el usuario lo pide** desde Expandir → Atajos, y se pueden quitar desde el mismo sitio. En X11 se registran como en Windows.
5. **Sin exclusión de captura** (sustituido por [ADR-023](ADR-023-gnome-capture-exclusion.md) en GNOME 50)**:** la UI indica siempre "Visible en capturas" y explica que los demás verán el overlay si se comparte la pantalla completa. Nunca se presenta como oculto.
6. **Distribución:** `.deb` y AppImage (`tauri.linux.conf.json`), compilados en Ubuntu 22.04 para admitir versiones antiguas de glibc.

## Alternativas consideradas

- **`pipewire-rs`:** no funciona con PulseAudio y necesita `clang` para compilar.
- **Portal `GlobalShortcuts`:** es la vía estándar, pero depende de la versión del escritorio y de que la app esté instalada con un identificador. Es el reemplazo natural de los atajos de GNOME más adelante.
- **Wayland nativo con `layer-shell`:** GNOME no lo admite.

## Consecuencias

- **Privacidad:** al compartir la pantalla completa, el overlay se ve, salvo con la extensión de [ADR-023](ADR-023-gnome-capture-exclusion.md). Hay que compartir una ventana u ocultarlo.
- `tauri.linux.conf.json` repite la definición de la ventana, porque Tauri reemplaza la lista completa. La única diferencia es `resizable: true`: con tamaño fijo, GTK impone una altura mínima de 200 px. Un cambio en la ventana hay que hacerlo en los dos archivos.
- Mover la app a otra ruta deja los atajos de GNOME sin efecto; la UI lo detecta y ofrece configurarlos de nuevo.
- El "modo comunicaciones" ([ADR-016](ADR-016-capture-consent-and-echo.md)) es exclusivo de Windows y no se muestra en Linux.
- CI compila, prueba y captura audio real en Ubuntu, con un servidor privado y dispositivos virtuales.
