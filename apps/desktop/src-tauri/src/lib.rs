//! AI Meeting Copilot desktop runtime.
//!
//! Module layout follows `docs/01-architecture/repo-structure.md`.

mod audio;
mod commands;
mod hotkeys;
mod overlay;
mod transcription;
mod windows;

use tauri::Manager;

use overlay::OverlayController;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .manage(OverlayController::default())
        .setup(|app| {
            let handle = app.handle();
            let controller = app.state::<OverlayController>();
            controller.init(handle)?;
            let failures = hotkeys::register_defaults(handle);
            for failure in &failures {
                eprintln!(
                    "hotkey {} not registered: {}",
                    failure.accelerator, failure.reason
                );
            }
            controller.set_hotkey_failures(handle, failures);
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::app_info,
            commands::get_overlay_status,
            commands::set_overlay_mode,
            commands::set_capture_exclusion,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
