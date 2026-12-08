//! Persistent SQLite state controller, model listing, and update checks (ADR-020).

use std::sync::{Mutex, MutexGuard};

use copilot_contracts::{LlmProviderId, ModelInfo, ModelProfile, ModelsResponse};
use copilot_storage::updates::{UpdateStatus, is_newer_semver};
use copilot_storage::{AppSettings, HistorySessionSummary, Storage};
use tauri::{AppHandle, Manager};

use crate::audio::AudioController;
use crate::overlay::OverlayController;
use crate::suggestions::SuggestionController;
use crate::transcription::TranscriptionController;

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

#[derive(Default)]
pub struct StorageController {
    storage: Mutex<Option<Storage>>,
}

impl StorageController {
    /// Opens `app_data_dir()/copilot.db` (or in-memory fallback) and applies
    /// persisted settings to all controllers.
    pub fn init(
        &self,
        app: &AppHandle,
        overlay: &OverlayController,
        audio: &AudioController,
        transcription: &TranscriptionController,
        suggestions: &SuggestionController,
    ) {
        let opened = app
            .path()
            .app_data_dir()
            .ok()
            .and_then(|dir| Storage::open(&dir.join("copilot.db")).ok())
            .or_else(|| Storage::open_in_memory().ok());

        if let Some(st) = opened {
            if let Ok(cfg) = st.load_settings() {
                let _ = overlay.set_capture_exclusion(app, cfg.capture_excluded);
                let _ = audio.set_communications_mode(cfg.communications_mode);
                let _ = transcription.set_config(cfg.language, cfg.vocabulary_prompt.clone());
                let _ = suggestions.set_preferences(
                    cfg.suggestion_style,
                    cfg.suggestion_depth,
                    cfg.language,
                    cfg.model_profile,
                );
            }
            *lock(&self.storage) = Some(st);
        }
    }

    pub fn get_settings(&self) -> Result<AppSettings, String> {
        let guard = lock(&self.storage);
        let st = guard
            .as_ref()
            .ok_or_else(|| "Almacenamiento no inicializado".to_string())?;
        st.load_settings().map_err(|e| e.to_string())
    }

    pub fn update_settings(&self, f: impl FnOnce(&mut AppSettings)) -> Result<AppSettings, String> {
        let guard = lock(&self.storage);
        let st = guard
            .as_ref()
            .ok_or_else(|| "Almacenamiento no inicializado".to_string())?;
        let mut cfg = st.load_settings().map_err(|e| e.to_string())?;
        f(&mut cfg);
        st.save_settings(&cfg).map_err(|e| e.to_string())?;
        Ok(cfg)
    }

    pub fn list_history_sessions(&self) -> Result<Vec<HistorySessionSummary>, String> {
        let guard = lock(&self.storage);
        let st = guard
            .as_ref()
            .ok_or_else(|| "Almacenamiento no inicializado".to_string())?;
        st.list_history_sessions().map_err(|e| e.to_string())
    }

    pub fn delete_history_session(&self, session_id: &str) -> Result<bool, String> {
        let guard = lock(&self.storage);
        let st = guard
            .as_ref()
            .ok_or_else(|| "Almacenamiento no inicializado".to_string())?;
        st.delete_history_session(session_id)
            .map_err(|e| e.to_string())
    }

    pub fn clear_history(&self) -> Result<(), String> {
        let guard = lock(&self.storage);
        let st = guard
            .as_ref()
            .ok_or_else(|| "Almacenamiento no inicializado".to_string())?;
        st.clear_history().map_err(|e| e.to_string())
    }

    pub fn list_models(&self, transcription: &TranscriptionController) -> ModelsResponse {
        if let Some(rt) = transcription.realtime_client()
            && let Ok(res) = rt.list_models()
        {
            return res;
        }
        ModelsResponse {
            models: vec![ModelInfo {
                id: "fake:synthetic".try_into().unwrap(),
                provider: LlmProviderId::Fake,
                model: "synthetic".try_into().unwrap(),
                profile: ModelProfile::UltraFast,
                available: true,
            }],
        }
    }

    pub fn check_for_updates(
        &self,
        transcription: &TranscriptionController,
    ) -> Result<UpdateStatus, String> {
        let current = env!("CARGO_PKG_VERSION").to_string();
        let endpoint = std::env::var("COPILOT_UPDATE_ENDPOINT")
            .ok()
            .filter(|s| !s.trim().is_empty());

        let Some(url) = endpoint else {
            return Ok(UpdateStatus {
                current_version: current.clone(),
                latest_version: Some(current),
                update_available: false,
                release_url: None,
                notes: None,
            });
        };

        let rt = transcription
            .realtime_client()
            .ok_or_else(|| "Comprobación de actualizaciones no disponible offline".to_string())?;
        let (latest, release_url, notes) = rt.fetch_update_manifest(&url)?;
        let update_available = is_newer_semver(&current, &latest);
        Ok(UpdateStatus {
            current_version: current,
            latest_version: Some(latest),
            update_available,
            release_url,
            notes,
        })
    }
}
