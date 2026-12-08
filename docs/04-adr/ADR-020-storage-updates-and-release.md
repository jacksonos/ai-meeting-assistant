---
id: ADR-020
title: Persistencia local SQLite, actualizaciones y release Windows (M7)
status: accepted
date: 2026-12-08
amends: [ADR-008]
resolves: []
related:
  [
    ADR-008-sqlite-postgresql.md,
    ADR-010-no-audio-storage.md,
    ../03-security/threat-model.md,
    ../05-plan/milestones/M7-professional-release.md,
    ../06-quality/release-checklist.md,
    ../08-review/open-issues.md,
  ]
---

# ADR-020: Persistencia local SQLite, actualizaciones y release Windows (M7)

## Estado

accepted (2026-12-08)

## Contexto

M7 prepara el producto para distribución profesional en Windows 11: configuración persistente, historial local **opcional** (desactivado por defecto según [ADR-010](ADR-010-no-audio-storage.md) y [security-privacy](../03-security/security-privacy.md)), gestión de modelos desde el overlay, comprobación de actualizaciones, instaladores Windows (NSIS/MSI), modelo de amenazas ([OI-07](../08-review/open-issues.md#oi-07)) y checklist operativa ([OI-12](../08-review/open-issues.md#oi-12)).

## Decisión

1. **Crate puro Rust `copilot-storage` (`apps/desktop/crates/storage`):**
   - Usa `rusqlite` con `features = ["bundled"]` para no depender de librerías SQLite del sistema ni en Linux ni en Windows.
   - Tablas idempotentes en `app_data_dir()/copilot.db`: `settings`, `history_sessions`, `history_segments` y `user_knowledge`.
   - **Privacidad por defecto:** `history_enabled` es `false` por defecto. `Storage::save_history_session` devuelve `Ok(false)` y no escribe nada en disco mientras esté desactivado. El usuario puede borrar sesiones individuales o limpiar todo el historial en un clic.
2. **Comprobación segura de actualizaciones:**
   - Comparación semver pura (`is_newer_semver`) contra un manifiesto JSON opcional (`COPILOT_UPDATE_ENDPOINT`).
   - En v1 no descarga ni ejecuta binarios sin firma de forma silenciosa; informa la versión disponible y enlaza a la release oficial (mitiga riesgo de cadena de suministro hasta contar con firma Authenticode).
3. **Empaquetado Windows NSIS + MSI:**
   - `tauri.conf.json` configura `installMode: "currentUser"` (sin requerir privilegios de administrador) y `webviewInstallMode: "downloadBootstrapper"`.
   - `.github/workflows/release.yml` compila instaladores `.exe` (NSIS) y `.msi` en `windows-latest`, genera `SHA256SUMS.txt` y los adjunta a la release.
4. **Modelo de amenazas y cumplimiento (`threat-model.md`):**
   - Documenta activos, límites de confianza, análisis STRIDE, acuerdos de retención cero requeridos a proveedores y obligaciones de consentimiento/RGPD (base para resolver OI-07).

## Alternativas consideradas

- **Descarga automática silenciosa sin firma:** descartada por seguridad (SmartScreen y riesgo de ejecución arbitraria).

## Consecuencias

- Las preferencias de captura, audio, transcripción y sugerencias sobreviven entre reinicios en Windows.
- La firma Authenticode comercial queda documentada como paso previo a distribución pública en [release-checklist](../06-quality/release-checklist.md).
