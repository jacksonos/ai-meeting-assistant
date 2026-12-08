//! Tauri commands exposed to the overlay UI.

use copilot_audio_core::engine::AudioStatus;
use copilot_audio_core::{Channel, DeviceInfo, DeviceSelection};
use copilot_contracts::{
    ModelProfile, SuggestionDepth, SuggestionStyle, TranscriptionLanguageMode,
};
use copilot_transcription_core::TranscriptionStatus;
use copilot_transcription_core::realtime_client::SuggestionPreferencesPayload;
use serde::Serialize;
use tauri::{AppHandle, State};

use crate::audio::AudioController;
use crate::overlay::{OverlayController, OverlayStatus};
use crate::suggestions::SuggestionController;
use crate::transcription::TranscriptionController;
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
    enabled: bool,
) -> Result<AudioStatus, String> {
    audio.set_communications_mode(enabled)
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
    language: TranscriptionLanguageMode,
    vocabulary_prompt: String,
) -> Result<TranscriptionStatus, String> {
    transcription.set_config(language, vocabulary_prompt)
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
    style: SuggestionStyle,
    depth: SuggestionDepth,
    language: TranscriptionLanguageMode,
    model_profile: ModelProfile,
) -> Result<SuggestionPreferencesPayload, String> {
    suggestions.set_preferences(style, depth, language, model_profile)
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
