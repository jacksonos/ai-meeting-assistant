//! Pure-Rust live transcription core (ADR-012, ADR-017). Compiles and tests on Linux.

use serde::{Deserialize, Serialize};

pub mod batcher;
pub mod config;
pub mod engine;
pub mod gateway_client;
pub mod normalizer;
pub mod openai;
pub mod provider;
pub mod realtime_client;
#[cfg(feature = "testing")]
pub mod testing;

pub use config::TranscriptionConfig;
pub use engine::TranscriptionEngine;

/// Per-channel transcription connection state published to the UI.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum ChannelTranscriptionState {
    #[default]
    Idle,
    Connecting,
    Streaming,
    Reconnecting {
        attempt: u32,
    },
    Error {
        message: String,
    },
}

/// Overall transcription status published to the UI.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TranscriptionStatus {
    pub session_id: Option<String>,
    pub language: copilot_contracts::TranscriptionLanguageMode,
    pub vocabulary_prompt: String,
    pub system: ChannelTranscriptionState,
    pub microphone: ChannelTranscriptionState,
}

impl Default for TranscriptionStatus {
    fn default() -> Self {
        Self {
            session_id: None,
            language: copilot_contracts::TranscriptionLanguageMode::Auto,
            vocabulary_prompt: String::new(),
            system: ChannelTranscriptionState::Idle,
            microphone: ChannelTranscriptionState::Idle,
        }
    }
}

/// Errors surfaced by token clients, ASR adapters, and the transcription engine.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum TranscriptionError {
    #[error("authentication failed: {0}")]
    Unauthorized(String),
    #[error("rate limited: {0}")]
    RateLimited(String),
    #[error("gateway request failed: {0}")]
    Gateway(String),
    #[error("ASR transport error: {0}")]
    Transport(String),
    #[error("ASR protocol error: {0}")]
    Protocol(String),
    #[error("transcription provider error: {0}")]
    Provider(String),
    #[error("invalid configuration: {0}")]
    Config(String),
}

impl TranscriptionError {
    /// Whether reconnecting with backoff is appropriate for this error.
    pub fn is_retryable(&self) -> bool {
        matches!(
            self,
            Self::RateLimited(_) | Self::Gateway(_) | Self::Transport(_) | Self::Protocol(_)
        )
    }
}
