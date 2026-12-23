//! System + microphone capture, normalisation, VAD and buffering.
//!
//! Implemented in M2. See `docs/01-architecture/desktop/audio-engine.md`.
//!
//! Windows captures through WASAPI and Linux through the PulseAudio API
//! (ADR-022); elsewhere only the synthetic backend exists.

mod controller;
#[cfg(windows)]
mod format;
#[cfg(windows)]
mod hresult;
#[cfg(target_os = "linux")]
mod pulse_backend;
#[cfg(windows)]
mod wasapi_backend;

pub use controller::AudioController;
