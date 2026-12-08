//! WASAPI loopback + microphone capture, normalisation, VAD and buffering.
//!
//! Implemented in M2. See `docs/01-architecture/desktop/audio-engine.md`.
//!
//! The WASAPI backend only exists on Windows; elsewhere this module is empty.

// Wired in M2 task 11.
#[cfg(windows)]
#[allow(dead_code)]
mod format;
#[cfg(windows)]
#[allow(dead_code)]
mod hresult;
#[cfg(windows)]
#[allow(dead_code)]
mod wasapi_backend;

#[cfg(windows)]
#[allow(unused_imports)]
pub use wasapi_backend::{WasapiBackend, WasapiOptions};
