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
//! | `set_communications_mode` | `{ enabled: boolean }` | `AudioStatus`. Default off. Never blocks; the engine is not recreated. While Idle/Paused-closed it applies at the next stream open; while Listening the microphone channel is reopened (via `select_device` with its current selection) so it applies within moments. |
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
//! Windows: WASAPI. Linux: PulseAudio API (ADR-022). Debug builds with the `synthetic-audio` feature (off by
//! default; `pnpm dev:desktop` enables it) and `COPILOT_AUDIO_BACKEND=synthetic`:
//! `FakeBackend` with speech-like audio. Other systems: synthetic when the
//! feature is enabled, otherwise audio is unavailable and commands return an error.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

use copilot_audio_core::backend::CaptureBackend;
use copilot_audio_core::engine::{AudioEngine, AudioLevels, AudioStatus, EngineConfig};
use copilot_audio_core::{Channel, DeviceInfo, DeviceSelection};
use tauri::{AppHandle, Emitter};

use crate::overlay::MAIN_WINDOW;

pub const STATUS_EVENT: &str = "audio://status";
pub const LEVELS_EVENT: &str = "audio://levels";
const SHUT_DOWN: &str = "El motor de audio está detenido";
const UNAVAILABLE: &str = "audio no disponible en esta plataforma";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BackendKind {
    #[cfg(windows)]
    Wasapi,
    #[cfg(target_os = "linux")]
    Pulse,
    #[cfg(feature = "synthetic-audio")]
    Synthetic,
}

/// Pure selection logic. `env` is the value of `COPILOT_AUDIO_BACKEND`.
/// `None` means no backend exists in this build (unsupported system, no feature).
#[cfg_attr(not(feature = "synthetic-audio"), allow(unused_variables))]
fn select_backend(env: Option<&str>, debug: bool) -> Option<BackendKind> {
    #[cfg(feature = "synthetic-audio")]
    if !cfg!(any(windows, target_os = "linux")) || (debug && env == Some("synthetic")) {
        return Some(BackendKind::Synthetic);
    }
    #[cfg(windows)]
    return Some(BackendKind::Wasapi);
    #[cfg(target_os = "linux")]
    return Some(BackendKind::Pulse);
    #[cfg(not(any(windows, target_os = "linux")))]
    None
}

/// `comms` is the shared communications-mode flag read by the WASAPI backend
/// each time it opens a stream.
#[cfg_attr(not(windows), allow(unused_variables))]
fn make_backend(kind: BackendKind, comms: &Arc<AtomicBool>) -> Box<dyn CaptureBackend> {
    match kind {
        #[cfg(windows)]
        BackendKind::Wasapi => Box::new(super::wasapi_backend::WasapiBackend::with_shared_flag(
            Arc::clone(comms),
        )),
        #[cfg(target_os = "linux")]
        BackendKind::Pulse => Box::new(super::pulse_backend::PulseBackend::default()),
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
    enabled: [bool; 2],
    selection: [DeviceSelection; 2],
}

fn idx(c: Channel) -> usize {
    match c {
        Channel::System => 0,
        Channel::Microphone => 1,
    }
}

type StatusObserver = Arc<Mutex<Option<Box<dyn Fn(&AudioStatus) + Send + Sync>>>>;

pub struct AudioController {
    /// `None`: no backend in this build; commands return `UNAVAILABLE`.
    available: bool,
    communications_mode: Arc<AtomicBool>,
    app: Mutex<Option<AppHandle>>,
    status_observer: StatusObserver,
    inner: Mutex<Inner>,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

impl Default for AudioController {
    fn default() -> Self {
        let env = std::env::var("COPILOT_AUDIO_BACKEND").ok();
        Self::with_backend(select_backend(env.as_deref(), cfg!(debug_assertions)))
    }
}

impl AudioController {
    fn with_backend(kind: Option<BackendKind>) -> Self {
        let communications_mode = Arc::new(AtomicBool::new(false));
        let engine = kind.map(|k| {
            Arc::new(AudioEngine::new(
                make_backend(k, &communications_mode),
                EngineConfig::default(),
            ))
        });
        Self {
            available: engine.is_some(),
            communications_mode,
            app: Mutex::new(None),
            status_observer: Arc::new(Mutex::new(None)),
            inner: Mutex::new(Inner {
                engine,
                enabled: [true, true],
                selection: [DeviceSelection::Default, DeviceSelection::Default],
            }),
        }
    }

    /// Connects the engine callbacks to the main window. Call once in setup.
    pub fn init(&self, app: &AppHandle) {
        *lock(&self.app) = Some(app.clone());
        if let Some(engine) = lock(&self.inner).engine.as_ref() {
            Self::attach(engine, app, &self.status_observer);
        }
    }

    /// Registers a secondary observer invoked on every audio status change.
    pub fn set_status_observer(&self, cb: Box<dyn Fn(&AudioStatus) + Send + Sync>) {
        *lock(&self.status_observer) = Some(cb);
    }

    /// Takes the frame receiver for `channel` so transcription can consume it.
    pub fn subscribe(&self, channel: Channel) -> Option<copilot_audio_core::queue::FrameReceiver> {
        self.engine().ok()?.subscribe(channel)
    }

    fn attach(engine: &AudioEngine, app: &AppHandle, observer: &StatusObserver) {
        let a = app.clone();
        let obs = Arc::clone(observer);
        engine.on_status(Box::new(move |s: AudioStatus| {
            if let Some(cb) = lock(&obs).as_ref() {
                cb(&s);
            }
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
            .ok_or_else(|| self.missing())
    }

    fn missing(&self) -> String {
        if self.available {
            SHUT_DOWN
        } else {
            UNAVAILABLE
        }
        .to_string()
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
        let e = inner.engine.clone().ok_or_else(|| self.missing())?;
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
        let e = inner.engine.clone().ok_or_else(|| self.missing())?;
        inner.selection[idx(channel)] = selection.clone();
        drop(inner);
        e.select_device(channel, selection);
        Ok(e.status())
    }

    /// Stores the flag read by the WASAPI backend at every stream open. The
    /// engine is never recreated and this never blocks. If listening, the
    /// microphone channel is reopened (`select_device` with its current
    /// selection reopens an enabled channel) so the change takes effect now;
    /// otherwise it applies at the next open.
    pub fn set_communications_mode(&self, enabled: bool) -> Result<AudioStatus, String> {
        let (e, selection, mic_enabled) = {
            let inner = lock(&self.inner);
            let e = inner.engine.clone().ok_or_else(|| self.missing())?;
            (
                e,
                inner.selection[idx(Channel::Microphone)].clone(),
                inner.enabled[idx(Channel::Microphone)],
            )
        };
        let previous = self.communications_mode.swap(enabled, Ordering::AcqRel);
        if previous != enabled && mic_enabled {
            // No-op in the supervisor unless currently listening.
            e.select_device(Channel::Microphone, selection);
        }
        Ok(e.status())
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
        assert_eq!(select_backend(None, true), Some(BackendKind::Wasapi));
        assert_eq!(
            select_backend(Some("synthetic"), false),
            Some(BackendKind::Wasapi)
        );
        assert_eq!(
            select_backend(Some("other"), true),
            Some(BackendKind::Wasapi)
        );
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn linux_defaults_to_pulse() {
        assert_eq!(select_backend(None, true), Some(BackendKind::Pulse));
        assert_eq!(
            select_backend(Some("synthetic"), false),
            Some(BackendKind::Pulse)
        );
    }

    #[cfg(feature = "synthetic-audio")]
    #[test]
    fn synthetic_only_in_debug_with_env() {
        assert_eq!(
            select_backend(Some("synthetic"), true),
            Some(BackendKind::Synthetic)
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
    fn communications_mode_never_blocks_or_rejects() {
        // Never the platform backend: a unit test must not open a real microphone.
        let c = AudioController::with_backend(Some(BackendKind::Synthetic));
        assert!(c.set_communications_mode(true).is_ok());
        c.start_listening().unwrap();
        assert!(c.set_communications_mode(false).is_ok());
        assert!(c.set_communications_mode(true).is_ok());
        c.shutdown();
        assert!(c.status().is_err());
    }
}
