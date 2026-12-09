//! Direct streaming client to the ASR provider using an ephemeral token (ADR-012, ADR-017).

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

use copilot_audio_core::Channel;
use copilot_contracts::{TranscriptSegment, TranscriptionLanguageMode, TranscriptionTokenResponse};
use copilot_transcription_core::gateway_client::GatewayTokenClient;
use copilot_transcription_core::provider::{
    AsrAdapter, AsrConnection, BoxFuture, StreamConfig, TokenClient,
};
use copilot_transcription_core::realtime_client::GatewayRealtimeClient;
use copilot_transcription_core::{
    MultiProviderAsrAdapter, TranscriptionConfig, TranscriptionEngine, TranscriptionError,
    TranscriptionStatus,
};
use tauri::{AppHandle, Emitter};

use crate::audio::AudioController;
use crate::live_answers::{LiveAnswerMapper, parse_flag};
use crate::overlay::MAIN_WINDOW;
use crate::suggestions::SUGGESTION_EVENT;

pub const SEGMENT_EVENT: &str = "transcription://segment";
pub const STATUS_EVENT: &str = "transcription://status";
const NOT_INITIALIZED: &str = "El motor de transcripción no está inicializado";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BackendKind {
    Gateway,
    #[cfg(feature = "synthetic-audio")]
    Synthetic,
}

#[cfg_attr(not(feature = "synthetic-audio"), allow(unused_variables))]
fn select_backend(env: Option<&str>, gateway_url_set: bool, debug: bool) -> BackendKind {
    #[cfg(feature = "synthetic-audio")]
    if (debug && env == Some("synthetic")) || (!cfg!(windows) && !gateway_url_set) {
        return BackendKind::Synthetic;
    }
    BackendKind::Gateway
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// Picks the classic or the Gemini Live full-duplex adapter at connect time (ADR-022),
/// so the mode can be flipped at runtime followed by a session restart.
struct SwitchableAsrAdapter {
    live: Arc<AtomicBool>,
    classic: MultiProviderAsrAdapter,
    full: MultiProviderAsrAdapter,
}

impl AsrAdapter for SwitchableAsrAdapter {
    fn name(&self) -> &'static str {
        "switchable-multi-provider"
    }

    fn connect<'a>(
        &'a self,
        token: &'a TranscriptionTokenResponse,
        config: &'a StreamConfig,
    ) -> BoxFuture<'a, Result<AsrConnection, TranscriptionError>> {
        if self.live.load(Ordering::SeqCst) {
            self.full.connect(token, config)
        } else {
            self.classic.connect(token, config)
        }
    }
}

fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

#[derive(Default)]
pub struct TranscriptionController {
    live_answers: Arc<AtomicBool>,
    engine: Arc<Mutex<Option<Arc<TranscriptionEngine>>>>,
    realtime: Arc<Mutex<Option<Arc<GatewayRealtimeClient>>>>,
}

impl TranscriptionController {
    /// Subscribes to audio channels, starts the transcription engine, and
    /// attaches callbacks to `MAIN_WINDOW`. Call before `AudioController::init`.
    pub fn init(&self, app: &AppHandle, audio: &AudioController) {
        let sys_rx = audio.subscribe(Channel::System);
        let mic_rx = audio.subscribe(Channel::Microphone);

        let backend_env = std::env::var("COPILOT_TRANSCRIPTION_BACKEND").ok();
        let gateway_url = std::env::var("COPILOT_GATEWAY_URL").ok();
        let kind = select_backend(
            backend_env.as_deref(),
            gateway_url.as_deref().is_some_and(|u| !u.is_empty()),
            cfg!(debug_assertions),
        );

        let config = TranscriptionConfig {
            gateway_url: gateway_url
                .filter(|u| !u.is_empty())
                .unwrap_or_else(|| "http://127.0.0.1:8080".to_string()),
            auth_token: std::env::var("COPILOT_GATEWAY_TOKEN")
                .ok()
                .filter(|t| !t.is_empty()),
            api_key: std::env::var("COPILOT_GATEWAY_API_KEY")
                .ok()
                .filter(|k| !k.is_empty()),
            ..TranscriptionConfig::default()
        };

        self.live_answers.store(
            parse_flag(std::env::var("COPILOT_GEMINI_LIVE").ok().as_deref()),
            Ordering::SeqCst,
        );

        let (token_client, adapter): (Arc<dyn TokenClient>, Arc<dyn AsrAdapter>) = match kind {
            BackendKind::Gateway => (
                Arc::new(GatewayTokenClient::new(
                    config.gateway_url.clone(),
                    config.auth_token.clone(),
                    config.api_key.clone(),
                )),
                Arc::new(SwitchableAsrAdapter {
                    live: Arc::clone(&self.live_answers),
                    classic: MultiProviderAsrAdapter::new(),
                    full: MultiProviderAsrAdapter::new().with_live_answers(true),
                }),
            ),
            #[cfg(feature = "synthetic-audio")]
            BackendKind::Synthetic => (
                Arc::new(copilot_transcription_core::testing::FakeTokenClient::new()),
                Arc::new(copilot_transcription_core::testing::SyntheticAsrAdapter::new()),
            ),
        };

        let realtime_client = match kind {
            BackendKind::Gateway => Some(Arc::new(GatewayRealtimeClient::new(
                config.gateway_url.clone(),
                config.auth_token.clone(),
                config.api_key.clone(),
            ))),
            #[cfg(feature = "synthetic-audio")]
            BackendKind::Synthetic => None,
        };

        let engine = Arc::new(TranscriptionEngine::new(
            token_client,
            adapter,
            config,
            [sys_rx, mic_rx],
        ));

        let app_seg = app.clone();
        let rt_for_seg = realtime_client.clone();
        engine.on_segment(Box::new(move |seg: TranscriptSegment| {
            if let Some(rt) = rt_for_seg.as_ref() {
                rt.send(seg.clone());
            }
            if let Err(e) = app_seg.emit_to(MAIN_WINDOW, SEGMENT_EVENT, seg) {
                eprintln!("failed to emit {SEGMENT_EVENT}: {e}");
            }
        }));

        // Gemini Live full-duplex: model answers become the existing suggestion events.
        let app_ans = app.clone();
        let mapper = Mutex::new(LiveAnswerMapper::default());
        engine.on_model_answer(Box::new(move |answer| {
            let events = lock(&mapper).map(&answer, now_ms());
            for ev in events {
                if let Err(e) = app_ans.emit_to(MAIN_WINDOW, SUGGESTION_EVENT, ev) {
                    eprintln!("failed to emit {SUGGESTION_EVENT}: {e}");
                }
            }
        }));

        let app_status = app.clone();
        engine.on_status(Box::new(move |st: TranscriptionStatus| {
            if let Err(e) = app_status.emit_to(MAIN_WINDOW, STATUS_EVENT, st) {
                eprintln!("failed to emit {STATUS_EVENT}: {e}");
            }
        }));

        let engine_for_audio = Arc::clone(&engine);
        audio.set_status_observer(Box::new(move |audio_status| {
            engine_for_audio.sync_audio_status(audio_status);
        }));

        if let Ok(current_audio) = audio.status() {
            engine.sync_audio_status(&current_audio);
        }

        *lock(&self.realtime) = realtime_client;
        *lock(&self.engine) = Some(engine);
    }

    pub fn status(&self) -> Result<TranscriptionStatus, String> {
        let guard = lock(&self.engine);
        let engine = guard.as_ref().ok_or_else(|| NOT_INITIALIZED.to_string())?;
        Ok(engine.status())
    }

    pub fn set_config(
        &self,
        language: TranscriptionLanguageMode,
        vocabulary_prompt: String,
    ) -> Result<TranscriptionStatus, String> {
        let guard = lock(&self.engine);
        let engine = guard.as_ref().ok_or_else(|| NOT_INITIALIZED.to_string())?;
        engine.update_settings(language, vocabulary_prompt);
        Ok(engine.status())
    }

    pub fn gemini_live(&self) -> bool {
        self.live_answers.load(Ordering::SeqCst)
    }

    /// Enables/disables Gemini Live full-duplex mode and reconnects active sessions.
    pub fn set_gemini_live(&self, enabled: bool) -> Result<bool, String> {
        let guard = lock(&self.engine);
        let engine = guard.as_ref().ok_or_else(|| NOT_INITIALIZED.to_string())?;
        if self.live_answers.swap(enabled, Ordering::SeqCst) != enabled {
            engine.restart_sessions();
        }
        Ok(enabled)
    }

    pub fn realtime_client(&self) -> Option<Arc<GatewayRealtimeClient>> {
        lock(&self.realtime).clone()
    }

    pub fn shutdown(&self) {
        let engine = lock(&self.engine).take();
        drop(engine);
        let rt = lock(&self.realtime).take();
        drop(rt);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_defaults_to_gateway_when_env_unset() {
        if cfg!(windows) {
            assert_eq!(select_backend(None, false, true), BackendKind::Gateway);
            assert_eq!(select_backend(None, true, false), BackendKind::Gateway);
        }
    }

    #[cfg(feature = "synthetic-audio")]
    #[test]
    fn synthetic_selected_in_debug_with_env() {
        assert_eq!(
            select_backend(Some("synthetic"), true, true),
            BackendKind::Synthetic
        );
    }
}
