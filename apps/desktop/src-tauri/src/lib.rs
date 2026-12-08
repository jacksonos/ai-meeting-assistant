//! AI Meeting Copilot desktop runtime.
//!
//! Module layout follows `docs/01-architecture/repo-structure.md`.

mod audio;
mod commands;
mod hotkeys;
mod overlay;
mod suggestions;
mod transcription;
mod windows;

use tauri::Manager;

use audio::AudioController;
use overlay::OverlayController;
use suggestions::SuggestionController;
use transcription::TranscriptionController;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .manage(OverlayController::default())
        .manage(AudioController::default())
        .manage(TranscriptionController::default())
        .manage(SuggestionController::default())
        .setup(|app| {
            let handle = app.handle();
            let controller = app.state::<OverlayController>();
            controller.init(handle)?;
            app.state::<TranscriptionController>()
                .init(handle, &app.state::<AudioController>());
            app.state::<SuggestionController>()
                .init(handle, &app.state::<TranscriptionController>());
            app.state::<AudioController>().init(handle);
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
            commands::get_audio_status,
            commands::list_audio_devices,
            commands::start_listening,
            commands::stop_listening,
            commands::set_audio_paused,
            commands::set_channel_enabled,
            commands::set_audio_device,
            commands::set_communications_mode,
            commands::get_transcription_status,
            commands::set_transcription_config,
            commands::request_suggestion,
            commands::cancel_suggestion,
            commands::set_suggestion_preferences,
        ])
        .build(tauri::generate_context!())
        .expect("error while building tauri application")
        .run(|app, event| {
            if let tauri::RunEvent::Exit = event {
                app.state::<TranscriptionController>().shutdown();
                app.state::<AudioController>().shutdown();
            }
        });
}
