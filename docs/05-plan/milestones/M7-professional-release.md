---
id: M7
title: Professional Release
source: §10
estimate: 4–6 días
status: in-progress
related:
  [
    ../../03-security/security-privacy.md,
    ../../03-security/threat-model.md,
    ../../04-adr/ADR-020-storage-updates-and-release.md,
    ../../06-quality/performance-metrics.md,
    ../../06-quality/release-checklist.md,
  ]
---

# M7 — Professional Release

**Estimación:** 4–6 días

Diseño en [ADR-020](../../04-adr/ADR-020-storage-updates-and-release.md). Checklist operativa: [release-checklist](../../06-quality/release-checklist.md).

## Criterios de aceptación

Leyenda: [x] verificado · [~] implementado, pendiente de prueba manual/firma en Windows.

- [~] Instalador Windows (`tauri.conf.json` NSIS `currentUser` + MSI + `.github/workflows/release.yml` con `SHA256SUMS.txt`).
- [~] Actualizaciones (`is_newer_semver` + `check_for_updates` + botón en UI; sin descarga silenciosa sin firma).
- [x] Configuración persistente (`copilot-storage` SQLite + `StorageController`).
- [x] Historial opcional (`history_enabled = false` por defecto, con listado y borrado en UI).
- [x] Gestión de modelos (`GET /v1/models` + listado en UI).
- [x] Seguridad (`docs/03-security/threat-model.md`, redacción de logs, HMAC, `WDA_EXCLUDEFROMCAPTURE`).
- [~] Pruebas prolongadas ([release-checklist](../../06-quality/release-checklist.md) pendiente en Windows).
- [x] Documentación (`ADR-020`, `threat-model.md`, `release-checklist.md`).

**Regla:** no avanzar al siguiente milestone si falla algún criterio.
