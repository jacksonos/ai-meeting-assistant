---
id: ADR-016
title: Captura solo tras "Escuchar"; eco con aviso, sin cancelación en v1
status: accepted
date: 2026-12-08
resolves: [OI-02]
related:
  [ADR-015-audio-engine-design.md, ../08-review/open-issues.md, ../03-security/security-privacy.md]
---

# ADR-016: Captura solo tras "Escuchar"; eco con aviso, sin cancelación en v1

## Estado

accepted (2026-12-08)

## Contexto

- Capturar la voz de terceros exige que el usuario sepa en todo momento cuándo se está escuchando (OI-07, política de privacidad).
- Sin auriculares, el micrófono capta lo que suena por los altavoces y la reunión se transcribe dos veces (OI-02). La cancelación de eco real exige una dependencia C++ y alinear dos relojes que derivan.
- Windows puede aplicar su propia supresión de eco si el micrófono se abre en "modo comunicaciones", pero ese modo puede bajar el volumen de otras apps.

## Decisión

1. **La captura no empieza al abrir la app.** Arranca solo cuando el usuario pulsa **"Escuchar"** y se detiene con "Detener". `Ctrl+Alt+P` pausa o reanuda mientras se escucha. El overlay muestra siempre si se está capturando.
2. **Sin cancelación de eco en v1.** Se incluye un `EchoDetector` que correlaciona las envolventes de los dos canales. Si detecta eco, el overlay recomienda usar auriculares.
3. **"Modo comunicaciones" de Windows:** se implementa detrás de una opción **desactivada por defecto**. Se decidirá si activarlo tras probarlo a mano.

## Alternativas consideradas

- **Capturar al arrancar:** más cómodo, pero menos explícito para el usuario y para los demás participantes.
- **Cancelación de eco con `webrtc-audio-processing`:** C++ y varios días más de trabajo; se aplaza.
- **Modo comunicaciones activado por defecto:** riesgo de bajar el volumen de la reunión.

## Consecuencias

- Hace falta un estado "inactivo" explícito en el motor y en la UI.
- Con altavoces la calidad de la transcripción será peor; la app lo avisa en lugar de ocultarlo.
- OI-02 queda resuelto para v1; la cancelación de eco real queda como mejora posterior.
