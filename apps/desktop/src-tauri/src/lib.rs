//! AI Meeting Copilot desktop runtime.
//!
//! Module layout follows `docs/01-architecture/repo-structure.md`.

mod audio;
mod commands;
mod hotkeys;
mod transcription;
mod windows;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![commands::app_info])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
