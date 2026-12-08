//! `AudioController`: managed state that owns the [`AudioEngine`] and bridges
//! it to the UI.
//!
//! # IPC contract (consumed by the UI)
//!
//! Capture never starts on its own (ADR-016): only `start_listening` opens
//! streams. Commands apply asynchronously on the engine's supervisor thread;
//! the `Result<AudioStatus, String>` they return is the last *published*
//! status and may not yet reflect the command. The `audio://status` event is
//! authoritative. Errors are Spanish user-facing strings.
//!
//! ## Commands (arguments are camelCase)
//!
//! | command | args | returns |
//! |---|---|---|
//! | `get_audio_status` | - | `AudioStatus` |
//! | `list_audio_devices` | - | `DeviceInfo[]` (async; may take up to 5 s) |
//! | `start_listening` | - | `AudioStatus` (ignored unless Idle) |
//! | `stop_listening` | - | `AudioStatus` |
//! | `set_audio_paused` | `{ paused: boolean }` | `AudioStatus` (ignored when Idle) |
//! | `set_channel_enabled` | `{ channel: "system"\|"microphone", enabled: boolean }` | `AudioStatus` |
//! | `set_audio_device` | `{ channel, selection: DeviceSelection }` | `AudioStatus` |
//! | `set_communications_mode` | `{ enabled: boolean }` | `AudioStatus`; rejected with `"Detén la escucha para cambiar este ajuste"` unless Idle. Default off. |
//!
//! `DeviceSelection` is `{"kind":"default"}` or `{"kind":"specific","id":"<device id>"}`.
//! `DeviceInfo` is `{"id":"..","name":"..","kind":"render"|"capture","isDefault":true}`.
//!
//! ## Events (emitted to the `main` window)
//!
//! `audio://status`, only on change:
//! ```json
//! {"listening":"idle|listening|paused",
//!  "system":<ChannelStatus>, "microphone":<ChannelStatus>,
//!  "echoSuspected":false}
//! ```
//! (`ChannelStatus` is the serialisation of `supervisor::ChannelStatus`.)
//!
//! `audio://levels`, every ~66 ms while Listening:
//! ```json
//! {"system":<MeterSnapshot>, "microphone":<MeterSnapshot>, "echoSuspected":false}
//! ```
//!
//! ## Hotkey
//!
//! `Ctrl+Alt+P` toggles Listening <-> Paused natively and is a no-op while
//! Idle. It still emits `overlay://hotkey` with `{"action":"togglePause"}`.
//!
//! # Backend selection
//!
//! Windows: WASAPI. Debug builds with the `synthetic-audio` feature (default)
//! and `COPILOT_AUDIO_BACKEND=synthetic`: `FakeBackend` with speech-like audio.
//! Non-Windows: synthetic (when the feature is enabled).

use std::sync::{Arc, Mutex, MutexGuard};

use copilot_audio_core::engine::{AudioEngine, AudioLevels, AudioStatus, EngineConfig};
use copilot_audio_core::{Channel, DeviceInfo, DeviceSelection};
use tauri::{AppHandle, Emitter};

use crate::overlay::MAIN_WINDOW;

pub const STATUS_EVENT: &str = "audio://status";
pub const LEVELS_EVENT: &str = "audio://levels";
const STOP_TO_CHANGE: &str = "Detén la escucha para cambiar este ajuste";
const SHUT_DOWN: &str = "El motor de audio está detenido";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BackendKind {
    #[cfg(windows)]
    Wasapi,
    #[cfg(feature = "synthetic-audio")]
    Synthetic,
}

/// Pure selection logic. `env` is the value of `COPILOT_AUDIO_BACKEND`.
#[cfg_attr(not(feature = "synthetic-audio"), allow(unused_variables))]
fn select_backend(env: Option<&str>, debug: bool) -> BackendKind {
    #[cfg(feature = "synthetic-audio")]
    if !cfg!(windows) || (debug && env == Some("synthetic")) {
        return BackendKind::Synthetic;
    }
    #[cfg(windows)]
    return BackendKind::Wasapi;
    #[cfg(all(not(windows), not(feature = "synthetic-audio")))]
    compile_error!("a non-Windows build needs the `synthetic-audio` feature");
}

fn make_backend(
    kind: BackendKind,
    communications_mode: bool,
) -> Box<dyn copilot_audio_core::backend::CaptureBackend> {
    #[cfg(not(windows))]
    let _ = communications_mode;
    match kind {
        #[cfg(windows)]
        BackendKind::Wasapi if !communications_mode => {
            Box::new(super::wasapi_backend::WasapiBackend::new_default())
        }
        #[cfg(windows)]
        BackendKind::Wasapi => Box::new(super::wasapi_backend::WasapiBackend::new(
            super::wasapi_backend::WasapiOptions {
                communications_mode,
            },
        )),
        #[cfg(feature = "synthetic-audio")]
        BackendKind::Synthetic => {
            use copilot_audio_core::testing::{FakeBackend, Waveform};
            Box::new(
                FakeBackend::with_default_devices()
                    .with_waveform(Channel::System, Waveform::SpeechLike { amplitude: 0.3 })
                    .with_waveform(Channel::Microphone, Waveform::SpeechLike { amplitude: 0.2 }),
            )
        }
    }
}

struct Inner {
    engine: Option<Arc<AudioEngine>>,
    communications_mode: bool,
    enabled: [bool; 2],
    selection: [DeviceSelection; 2],
}

fn idx(c: Channel) -> usize {
    match c {
        Channel::System => 0,
        Channel::Microphone => 1,
    }
}

pub struct AudioController {
    kind: BackendKind,
    app: Mutex<Option<AppHandle>>,
    inner: Mutex<Inner>,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

impl Default for AudioController {
    fn default() -> Self {
        let env = std::env::var("COPILOT_AUDIO_BACKEND").ok();
        let kind = select_backend(env.as_deref(), cfg!(debug_assertions));
        Self {
            kind,
            app: Mutex::new(None),
            inner: Mutex::new(Inner {
                engine: Some(Arc::new(AudioEngine::new(
                    make_backend(kind, false),
                    EngineConfig::default(),
                ))),
                communications_mode: false,
                enabled: [true, true],
                selection: [DeviceSelection::Default, DeviceSelection::Default],
            }),
        }
    }
}

impl AudioController {
    /// Connects the engine callbacks to the main window. Call once in setup.
    pub fn init(&self, app: &AppHandle) {
        *lock(&self.app) = Some(app.clone());
        if let Some(engine) = lock(&self.inner).engine.as_ref() {
            Self::attach(engine, app);
        }
    }

    fn attach(engine: &AudioEngine, app: &AppHandle) {
        let a = app.clone();
        engine.on_status(Box::new(move |s: AudioStatus| {
            if let Err(e) = a.emit_to(MAIN_WINDOW, STATUS_EVENT, s) {
                eprintln!("failed to emit {STATUS_EVENT}: {e}");
            }
        }));
        let a = app.clone();
        engine.on_levels(Box::new(move |l: AudioLevels| {
            let _ = a.emit_to(MAIN_WINDOW, LEVELS_EVENT, l);
        }));
    }

    fn engine(&self) -> Result<Arc<AudioEngine>, String> {
        lock(&self.inner)
            .engine
            .clone()
            .ok_or_else(|| SHUT_DOWN.to_string())
    }

    pub fn status(&self) -> Result<AudioStatus, String> {
        Ok(self.engine()?.status())
    }

    pub fn list_devices(&self) -> Result<Vec<DeviceInfo>, String> {
        self.engine()?.list_devices().map_err(|e| e.to_string())
    }

    pub fn start_listening(&self) -> Result<AudioStatus, String> {
        let e = self.engine()?;
        e.start_listening();
        Ok(e.status())
    }

    pub fn stop_listening(&self) -> Result<AudioStatus, String> {
        let e = self.engine()?;
        e.stop_listening();
        Ok(e.status())
    }

    pub fn set_paused(&self, paused: bool) -> Result<AudioStatus, String> {
        let e = self.engine()?;
        e.set_paused(paused);
        Ok(e.status())
    }

    /// Hotkey entry point: no-op while Idle (capture never starts from a hotkey).
    pub fn toggle_paused(&self) {
        if let Ok(e) = self.engine() {
            e.toggle_paused();
        }
    }

    pub fn set_channel_enabled(
        &self,
        channel: Channel,
        enabled: bool,
    ) -> Result<AudioStatus, String> {
        let mut inner = lock(&self.inner);
        let e = inner.engine.clone().ok_or_else(|| SHUT_DOWN.to_string())?;
        inner.enabled[idx(channel)] = enabled;
        drop(inner);
        e.set_channel_enabled(channel, enabled);
        Ok(e.status())
    }

    pub fn select_device(
        &self,
        channel: Channel,
        selection: DeviceSelection,
    ) -> Result<AudioStatus, String> {
        let mut inner = lock(&self.inner);
        let e = inner.engine.clone().ok_or_else(|| SHUT_DOWN.to_string())?;
        inner.selection[idx(channel)] = selection.clone();
        drop(inner);
        e.select_device(channel, selection);
        Ok(e.status())
    }

    /// Recreates the engine with the new option. Only allowed while Idle.
    pub fn set_communications_mode(&self, enabled: bool) -> Result<AudioStatus, String> {
        let old = {
            let mut inner = lock(&self.inner);
            let current = inner.engine.clone().ok_or_else(|| SHUT_DOWN.to_string())?;
            if current.status().listening != copilot_audio_core::supervisor::ListeningState::Idle {
                return Err(STOP_TO_CHANGE.to_string());
            }
            if inner.communications_mode == enabled {
                return Ok(current.status());
            }
            let engine = Arc::new(AudioEngine::new(
                make_backend(self.kind, enabled),
                EngineConfig::default(),
            ));
            if let Some(app) = lock(&self.app).as_ref() {
                Self::attach(&engine, app);
            }
            for c in [Channel::System, Channel::Microphone] {
                engine.set_channel_enabled(c, inner.enabled[idx(c)]);
                engine.select_device(c, inner.selection[idx(c)].clone());
            }
            inner.communications_mode = enabled;
            inner.engine.replace(engine)
        };
        // Dropping the last Arc joins the old supervisor thread outside the lock.
        drop(old);
        let status = self.status()?;
        if let Some(app) = lock(&self.app).as_ref() {
            let _ = app.emit_to(MAIN_WINDOW, STATUS_EVENT, status.clone());
        }
        Ok(status)
    }

    /// Stops the engine (joins its thread). Further commands return an error.
    pub fn shutdown(&self) {
        let engine = lock(&self.inner).engine.take();
        drop(engine);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(windows)]
    #[test]
    fn windows_defaults_to_wasapi() {
        assert_eq!(select_backend(None, true), BackendKind::Wasapi);
        assert_eq!(
            select_backend(Some("synthetic"), false),
            BackendKind::Wasapi
        );
        assert_eq!(select_backend(Some("other"), true), BackendKind::Wasapi);
    }

    #[cfg(all(windows, feature = "synthetic-audio"))]
    #[test]
    fn synthetic_only_in_debug_with_env() {
        assert_eq!(
            select_backend(Some("synthetic"), true),
            BackendKind::Synthetic
        );
    }

    #[test]
    fn channel_args_parse() {
        let c: Channel = serde_json::from_str("\"system\"").unwrap();
        assert_eq!(c, Channel::System);
        let c: Channel = serde_json::from_str("\"microphone\"").unwrap();
        assert_eq!(c, Channel::Microphone);
        assert!(serde_json::from_str::<Channel>("\"mic\"").is_err());
    }

    #[test]
    fn device_selection_args_parse() {
        let d: DeviceSelection = serde_json::from_str(r#"{"kind":"default"}"#).unwrap();
        assert_eq!(d, DeviceSelection::Default);
        let d: DeviceSelection = serde_json::from_str(r#"{"kind":"specific","id":"x"}"#).unwrap();
        assert_eq!(d, DeviceSelection::Specific("x".into()));
    }

    #[cfg(feature = "synthetic-audio")]
    #[test]
    fn communications_mode_rejected_while_listening() {
        let c = AudioController::default();
        assert!(c.set_communications_mode(true).is_ok());
        c.start_listening().unwrap();
        for _ in 0..100 {
            if c.status().unwrap().listening != copilot_audio_core::supervisor::ListeningState::Idle
            {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert_eq!(
            c.set_communications_mode(false),
            Err(STOP_TO_CHANGE.to_string())
        );
        c.shutdown();
        assert!(c.status().is_err());
    }
}
