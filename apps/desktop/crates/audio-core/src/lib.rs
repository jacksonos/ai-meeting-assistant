//! Pure-Rust audio engine core (ADR-015). Testable on Linux.

use serde::{Deserialize, Serialize};

pub mod backend;
pub mod convert;
pub mod echo;
pub mod engine;
pub mod frame;
pub mod framer;
pub mod meter;
pub mod pipeline;
pub mod queue;
pub mod resample;
pub mod supervisor;
#[cfg(feature = "testing")]
pub mod testing;
pub mod vad;

pub use backend::{
    CaptureBackend, CaptureSink, CaptureStream, DeviceEvent, DeviceInfo, DeviceKind,
    DeviceSelection, EngineCommand, EngineEvent, EventSink,
};
pub use convert::{InputFormat, SampleKind};
pub use frame::AudioFrame;
pub use vad::Vad;

/// Audio source channel.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Channel {
    System,
    Microphone,
}

/// Format of the frames the engine emits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OutputFormat {
    pub sample_rate: u32,
    pub frame_ms: u32,
}

impl Default for OutputFormat {
    fn default() -> Self {
        Self {
            sample_rate: 24_000,
            frame_ms: 20,
        }
    }
}

impl OutputFormat {
    /// Mono samples in one output frame.
    pub fn samples_per_frame(&self) -> usize {
        (self.sample_rate as usize * self.frame_ms as usize) / 1000
    }
}

/// Errors surfaced by the audio engine and backends.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum AudioError {
    #[error("audio device not found: {0}")]
    DeviceNotFound(String),
    #[error("audio device unavailable: {0}")]
    DeviceUnavailable(String),
    #[error("unsupported audio format: {0}")]
    UnsupportedFormat(String),
    #[error("audio backend error: {0}")]
    Backend(String),
    #[error("invalid engine state: {0}")]
    InvalidState(String),
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_output_format_has_480_samples_per_frame() {
        assert_eq!(OutputFormat::default().samples_per_frame(), 480);
    }

    #[test]
    fn channel_serializes_lowercase() {
        assert_eq!(
            serde_json::to_string(&Channel::System).unwrap(),
            "\"system\""
        );
        assert_eq!(
            serde_json::to_string(&Channel::Microphone).unwrap(),
            "\"microphone\""
        );
    }
}
