---
title: Checklist operativa y de release (M7)
status: active
related:
  [
    ../05-plan/milestones/M7-professional-release.md,
    performance-metrics.md,
    ../08-review/open-issues.md,
  ]
---

# Checklist operativa y de release (M7)

Cubre los aspectos operativos pendientes ([OI-12](../08-review/open-issues.md#oi-12)) antes de publicar una versión comercial en Windows 11.

| Área                    | Qué verificar                                                                                               | Estado |
| ----------------------- | ----------------------------------------------------------------------------------------------------------- | ------ |
| **Instalador NSIS/MSI** | Instalar como usuario estándar (`currentUser`), actualizar de versión anterior y desinstalar limpiamente    | ⏳     |
| **SmartScreen / Firma** | Firmar `.exe` y `.msi` con certificado Authenticode (EV o Trusted Signing) y verificar `SHA256SUMS.txt`     | ⏳     |
| **Pruebas prolongadas** | Reunión continua de 60 minutos ejecutando `apps/desktop/scripts/measure-resources.ps1`; sin fugas de RAM    | ⏳     |
| **Múltiples pantallas** | Probar anclaje arriba a la derecha en monitores secundarios y escalado DPI 100% / 125% / 150%               | ⏳     |
| **Resiliencia offline** | Arrancar sin gateway/red: la app abre, guarda configuración local y muestra error no bloqueante al escuchar | ⏳     |
| **Actualizaciones**     | Comprobar endpoint de manifiesto (`COPILOT_UPDATE_ENDPOINT`) y aviso cuando hay versión superior            | ⏳     |
