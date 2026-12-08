//! Tauri commands exposed to the overlay UI.

use serde::Serialize;
use tauri::{AppHandle, State};

use crate::overlay::{OverlayController, OverlayStatus};
use crate::windows::OverlayMode;

#[derive(Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AppInfo {
    pub name: &'static str,
    pub version: &'static str,
}

#[tauri::command]
pub fn app_info() -> AppInfo {
    AppInfo {
        name: "AI Meeting Copilot",
        version: env!("CARGO_PKG_VERSION"),
    }
}

#[tauri::command]
pub fn get_overlay_status(controller: State<'_, OverlayController>) -> OverlayStatus {
    controller.status()
}

#[tauri::command]
pub fn set_overlay_mode(
    app: AppHandle,
    controller: State<'_, OverlayController>,
    mode: OverlayMode,
) -> Result<OverlayStatus, String> {
    controller.set_mode(&app, mode)?;
    Ok(controller.status())
}

#[tauri::command]
pub fn set_capture_exclusion(
    app: AppHandle,
    controller: State<'_, OverlayController>,
    excluded: bool,
) -> Result<OverlayStatus, String> {
    controller.set_capture_exclusion(&app, excluded)?;
    Ok(controller.status())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn app_info_reports_crate_version() {
        let info = app_info();
        assert_eq!(info.version, env!("CARGO_PKG_VERSION"));
        assert_eq!(
            serde_json::to_value(&info).unwrap(),
            serde_json::json!({ "name": "AI Meeting Copilot", "version": env!("CARGO_PKG_VERSION") })
        );
    }
}
