//! Tauri commands exposed to the overlay UI.

use copilot_audio_core::engine::AudioStatus;
use copilot_audio_core::{Channel, DeviceInfo, DeviceSelection};
use copilot_contracts::{
    ModelProfile, ModelsResponse, SuggestionDepth, SuggestionStyle, TranscriptionLanguageMode,
};
use copilot_storage::updates::UpdateStatus;
use copilot_storage::{AppSettings, HistorySessionSummary};
use copilot_transcription_core::TranscriptionStatus;
use copilot_transcription_core::realtime_client::SuggestionPreferencesPayload;
use serde::Serialize;
use tauri::{AppHandle, State};

use crate::audio::AudioController;
use crate::overlay::{OverlayController, OverlayStatus};
use crate::storage::StorageController;
use crate::suggestions::SuggestionController;
use crate::transcription::TranscriptionController;
use crate::windows::OverlayMode;

#[derive(Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AppInfo {
    pub name: &'static str,
    pub version: &'static str,
    /// `std::env::consts::OS`: "windows", "linux"…
    pub platform: &'static str,
}

#[tauri::command]
pub fn app_info() -> AppInfo {
    AppInfo {
        name: "AI Meeting Copilot",
        version: env!("CARGO_PKG_VERSION"),
        platform: std::env::consts::OS,
    }
}

/// Binds (or removes) the shortcuts in the desktop's own settings, for sessions
/// where apps cannot register global hotkeys (ADR-022). Only on user request.
#[tauri::command(async)]
pub fn set_desktop_shortcuts(
    app: AppHandle,
    controller: State<'_, OverlayController>,
    enabled: bool,
) -> Result<OverlayStatus, String> {
    let setup = crate::hotkeys::set_desktop_shortcuts(enabled)?;
    controller.set_hotkeys(&app, setup);
    Ok(controller.status())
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
    storage: State<'_, StorageController>,
    excluded: bool,
) -> Result<OverlayStatus, String> {
    controller.set_capture_exclusion(&app, excluded)?;
    let _ = storage.update_settings(|s| s.capture_excluded = excluded);
    Ok(controller.status())
}

/// Installs (or removes) the GNOME extension that hides the overlay from screen
/// shares (ADR-023). Only on user request.
#[tauri::command(async)]
pub fn set_capture_extension(
    app: AppHandle,
    controller: State<'_, OverlayController>,
    installed: bool,
) -> Result<OverlayStatus, String> {
    #[cfg(target_os = "linux")]
    {
        crate::windows::gnome_capture::set_installed(installed)?;
        controller.refresh_capture(&app);
        Ok(controller.status())
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = (app, controller, installed);
        Err("Solo está disponible en GNOME".into())
    }
}

#[tauri::command]
pub fn get_audio_status(audio: State<'_, AudioController>) -> Result<AudioStatus, String> {
    audio.status()
}

/// Async so a slow device enumeration never blocks the main thread.
#[tauri::command(async)]
pub fn list_audio_devices(audio: State<'_, AudioController>) -> Result<Vec<DeviceInfo>, String> {
    audio.list_devices()
}

#[tauri::command]
pub fn start_listening(audio: State<'_, AudioController>) -> Result<AudioStatus, String> {
    audio.start_listening()
}

#[tauri::command]
pub fn stop_listening(audio: State<'_, AudioController>) -> Result<AudioStatus, String> {
    audio.stop_listening()
}

#[tauri::command]
pub fn set_audio_paused(
    audio: State<'_, AudioController>,
    paused: bool,
) -> Result<AudioStatus, String> {
    audio.set_paused(paused)
}

#[tauri::command]
pub fn set_channel_enabled(
    audio: State<'_, AudioController>,
    channel: Channel,
    enabled: bool,
) -> Result<AudioStatus, String> {
    audio.set_channel_enabled(channel, enabled)
}

#[tauri::command]
pub fn set_audio_device(
    audio: State<'_, AudioController>,
    channel: Channel,
    selection: DeviceSelection,
) -> Result<AudioStatus, String> {
    audio.select_device(channel, selection)
}

#[tauri::command]
pub fn set_communications_mode(
    audio: State<'_, AudioController>,
    storage: State<'_, StorageController>,
    enabled: bool,
) -> Result<AudioStatus, String> {
    let status = audio.set_communications_mode(enabled)?;
    let _ = storage.update_settings(|s| s.communications_mode = enabled);
    Ok(status)
}

#[tauri::command]
pub fn get_transcription_status(
    transcription: State<'_, TranscriptionController>,
) -> Result<TranscriptionStatus, String> {
    transcription.status()
}

#[tauri::command]
pub fn set_transcription_config(
    transcription: State<'_, TranscriptionController>,
    storage: State<'_, StorageController>,
    language: TranscriptionLanguageMode,
    vocabulary_prompt: String,
) -> Result<TranscriptionStatus, String> {
    let status = transcription.set_config(language, vocabulary_prompt.clone())?;
    let _ = storage.update_settings(|s| {
        s.language = language;
        s.vocabulary_prompt = vocabulary_prompt;
    });
    Ok(status)
}

#[tauri::command(async)]
pub fn request_suggestion(
    suggestions: State<'_, SuggestionController>,
    transcription: State<'_, TranscriptionController>,
    session_id: Option<String>,
    question: Option<String>,
) -> Result<(), String> {
    suggestions.request_suggestion(&transcription, session_id, question)
}

#[tauri::command(async)]
pub fn cancel_suggestion(
    suggestions: State<'_, SuggestionController>,
    transcription: State<'_, TranscriptionController>,
    session_id: Option<String>,
) -> Result<(), String> {
    suggestions.cancel_suggestion(&transcription, session_id)
}

#[tauri::command(async)]
pub fn set_suggestion_preferences(
    suggestions: State<'_, SuggestionController>,
    storage: State<'_, StorageController>,
    style: SuggestionStyle,
    depth: SuggestionDepth,
    language: TranscriptionLanguageMode,
    model_profile: ModelProfile,
) -> Result<SuggestionPreferencesPayload, String> {
    let res = suggestions.set_preferences(style, depth, language, model_profile)?;
    let _ = storage.update_settings(|s| {
        s.suggestion_style = style;
        s.suggestion_depth = depth;
        s.language = language;
        s.model_profile = model_profile;
    });
    Ok(res)
}

#[tauri::command]
pub fn get_app_settings(storage: State<'_, StorageController>) -> Result<AppSettings, String> {
    storage.get_settings()
}

#[tauri::command]
pub fn set_history_enabled(
    storage: State<'_, StorageController>,
    enabled: bool,
) -> Result<AppSettings, String> {
    storage.update_settings(|s| s.history_enabled = enabled)
}

#[tauri::command]
pub fn list_history_sessions(
    storage: State<'_, StorageController>,
) -> Result<Vec<HistorySessionSummary>, String> {
    storage.list_history_sessions()
}

#[tauri::command]
pub fn delete_history_session(
    storage: State<'_, StorageController>,
    session_id: String,
) -> Result<bool, String> {
    storage.delete_history_session(&session_id)
}

#[tauri::command]
pub fn clear_history(storage: State<'_, StorageController>) -> Result<(), String> {
    storage.clear_history()
}

#[tauri::command(async)]
pub fn list_models(
    storage: State<'_, StorageController>,
    transcription: State<'_, TranscriptionController>,
) -> ModelsResponse {
    storage.list_models(&transcription)
}

#[tauri::command(async)]
pub fn check_for_updates(
    storage: State<'_, StorageController>,
    transcription: State<'_, TranscriptionController>,
) -> Result<UpdateStatus, String> {
    storage.check_for_updates(&transcription)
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
            serde_json::json!({
                "name": "AI Meeting Copilot",
                "version": env!("CARGO_PKG_VERSION"),
                "platform": std::env::consts::OS,
            })
        );
    }
}
