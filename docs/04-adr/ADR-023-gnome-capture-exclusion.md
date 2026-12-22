---
id: ADR-023
title: Ocultar el overlay al compartir pantalla en GNOME
status: accepted
date: 2026-12-22
amends: [ADR-009, ADR-022]
resolves: []
related:
  [ADR-009-win32-capture-exclusion.md, ADR-022-linux-support.md, ../06-quality/linux-tests.md]
---

# ADR-023: Ocultar el overlay al compartir pantalla en GNOME

## Estado

accepted (2026-12-22). Sustituye el punto 5 de [ADR-022](ADR-022-linux-support.md).

## Contexto

Windows permite a una app excluir su ventana de las capturas (`WDA_EXCLUDEFROMCAPTURE`). GNOME 50 no: no existe en Wayland, en el portal ni en Mutter. Hay una propuesta sin integrar, [mutter!5466](https://gitlab.gnome.org/GNOME/mutter/-/merge_requests/5466).

Al compartir un monitor, Mutter copia la pantalla ya compuesta cuando el receptor usa memoria de GPU (DMA-BUF), y vuelve a dibujar la escena cuando usa memoria normal.

## Decisión

1. **Extensión de GNOME Shell propia** (`src-tauri/gnome-extension`), solo para las versiones probadas: hoy, GNOME 50.
2. **Dos piezas, ambas necesarias:**
   - un efecto en las ventanas de la app que solo las dibuja en el monitor real;
   - el ajuste de depuración `force-linear-blending` de Mutter, activo **mientras la app está abierta**. Hace que Mutter redibuje la escena para la grabación en vez de copiar la pantalla. Sin él, la ventana se ve en la ruta DMA-BUF.
3. **La app lo pide por D-Bus** (`Exclude` / `Release`). La extensión solo actúa sobre las ventanas del proceso que llama, y la petición termina cuando ese proceso se cierra.
4. **Instalación a petición del usuario**, desde Expandir → Privacidad, en su carpeta personal. GNOME la carga al volver a iniciar sesión. Se quita desde el mismo sitio.
5. **La UI dice "Oculto en capturas" solo si la extensión ha confirmado la petición.** En cualquier otro caso dice que el overlay es visible.

## Alternativas consideradas

- **Mutter modificado** ([gnome-hide-from-capture](https://github.com/Ninjaa-aa/gnome-hide-from-capture)): obliga a reemplazar el compositor del sistema y a retener sus actualizaciones de seguridad.
- **Solo el efecto** ([DisplayXR](https://github.com/DisplayXR/displayxr-runtime/pull/1620)): sirve para capturas de un área, pero no para el monitor completo con DMA-BUF (comprobado).
- **Ocultar la ventana mientras se comparte:** el usuario tampoco la vería.

## Consecuencias

- **Depende de detalles internos de Mutter**, no de una API estable. Antes de añadir una versión de GNOME a `metadata.json` y a `SHELL_VERSIONS`, hay que pasar `apps/desktop/scripts/test-linux-capture.sh` en ella. En una versión no incluida, el overlay vuelve a ser visible y la UI lo indica.
- Una actualización menor de GNOME 50 podría cambiar ese comportamiento sin que la app lo detecte.
- Cambiar `force-linear-blending` hace que Mutter reconstruya los monitores con la disposición guardada. Por eso se hace al abrir y cerrar la app, no en cada reunión; puede haber un parpadeo. Si había una disposición temporal de Super+P, la extensión la restaura; un giro de pantalla temporal se pierde.
- Se descartó recalcular solo el color de las vistas (`color-state-changed`): Mutter no restaura el encuadre y deja un fotograma mal dibujado.
- Mientras la app está abierta, la GPU trabaja algo más y los colores de las zonas transparentes pueden variar ligeramente.
- Si la app se cierra, sus ventanas siguen excluidas 2 s, hasta que GNOME termina de desvanecerlas.
- El overlay tampoco sale en las capturas de pantalla del propio usuario.
- No se ocultan el puntero, el icono de la app en el dock, ni lo que grabe una cámara o una capturadora externa.
- CI no ejecuta la prueba: necesita GNOME 50 y una GPU.
- Si Mutter integra la propuesta, debe reemplazar a esta extensión.
