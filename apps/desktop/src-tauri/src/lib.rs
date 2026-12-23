//! AI Meeting Copilot desktop runtime.
//!
//! Module layout follows `docs/01-architecture/repo-structure.md`.

mod audio;
mod commands;
mod hotkeys;
#[cfg(target_os = "linux")]
mod linux;
mod overlay;
mod storage;
mod suggestions;
mod transcription;
mod windows;

use tauri::Manager;

use audio::AudioController;
use overlay::OverlayController;
use storage::StorageController;
use suggestions::SuggestionController;
use transcription::TranscriptionController;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    #[cfg(target_os = "linux")]
    linux::use_xwayland();

    let builder = tauri::Builder::default();
    // Must be the first plugin: a second launch only forwards its arguments.
    #[cfg(target_os = "linux")]
    let builder = builder.plugin(tauri_plugin_single_instance::init(|app, args, _cwd| {
        hotkeys::handle_second_launch(app, &args);
    }));

    builder
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .manage(OverlayController::default())
        .manage(AudioController::default())
        .manage(TranscriptionController::default())
        .manage(SuggestionController::default())
        .manage(StorageController::default())
        .setup(|app| {
            // A desktop shortcut other than "show" must not start the app.
            #[cfg(target_os = "linux")]
            if hotkeys::action_from_args(std::env::args())
                .is_some_and(|a| a != hotkeys::HotkeyAction::ToggleVisibility)
            {
                std::process::exit(0);
            }
            let handle = app.handle();
            let controller = app.state::<OverlayController>();
            controller.init(handle)?;
            app.state::<TranscriptionController>()
                .init(handle, &app.state::<AudioController>());
            app.state::<SuggestionController>()
                .init(handle, &app.state::<TranscriptionController>());
            app.state::<StorageController>().init(
                handle,
                &app.state::<OverlayController>(),
                &app.state::<AudioController>(),
                &app.state::<TranscriptionController>(),
                &app.state::<SuggestionController>(),
            );
            app.state::<AudioController>().init(handle);
            let setup = hotkeys::setup(handle);
            for failure in &setup.failures {
                eprintln!(
                    "hotkey {} not registered: {}",
                    failure.accelerator, failure.reason
                );
            }
            controller.set_hotkeys(handle, setup);
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::app_info,
            commands::get_overlay_status,
            commands::set_overlay_mode,
            commands::set_capture_exclusion,
            commands::set_capture_extension,
            commands::set_desktop_shortcuts,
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
            commands::get_app_settings,
            commands::set_history_enabled,
            commands::list_history_sessions,
            commands::delete_history_session,
            commands::clear_history,
            commands::list_models,
            commands::check_for_updates,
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
