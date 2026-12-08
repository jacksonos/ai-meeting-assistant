//! WASAPI loopback + microphone capture, normalisation, VAD and buffering.
//!
//! Implemented in M2. See `docs/01-architecture/desktop/audio-engine.md`.
//!
//! The WASAPI backend only exists on Windows; elsewhere the synthetic backend
//! is used.

mod controller;
#[cfg(windows)]
mod format;
#[cfg(windows)]
mod hresult;
#[cfg(windows)]
mod wasapi_backend;

pub use controller::AudioController;
