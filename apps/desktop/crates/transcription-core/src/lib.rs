//! Pure-Rust live transcription core (ADR-012, ADR-017). Compiles and tests on Linux.

use serde::{Deserialize, Serialize};

pub mod batcher;
pub mod config;
pub mod engine;
pub mod gateway_client;
pub mod gemini;
pub mod normalizer;
pub mod openai;
pub mod provider;
pub mod realtime_client;
#[cfg(feature = "testing")]
pub mod testing;

pub use config::TranscriptionConfig;
pub use engine::{ModelAnswer, TranscriptionEngine};

use copilot_contracts::TranscriptionTokenResponse;
use gemini::GeminiLiveAdapter;
use openai::OpenAiRealtimeAdapter;
use provider::{AsrAdapter, AsrConnection, BoxFuture, StreamConfig};

/// Dispatches ASR WebSocket connections based on `TranscriptionTokenResponse.provider`.
#[derive(Debug, Default)]
pub struct MultiProviderAsrAdapter {
    openai: OpenAiRealtimeAdapter,
    gemini: GeminiLiveAdapter,
}

impl MultiProviderAsrAdapter {
    pub fn new() -> Self {
        Self::default()
    }

    /// Enables Gemini Live full-duplex mode (model answers). Off by default.
    pub fn with_live_answers(mut self, live_answers: bool) -> Self {
        self.gemini = self.gemini.with_live_answers(live_answers);
        self
    }
}

impl AsrAdapter for MultiProviderAsrAdapter {
    fn name(&self) -> &'static str {
        "multi-provider"
    }

    fn connect<'a>(
        &'a self,
        token: &'a TranscriptionTokenResponse,
        config: &'a StreamConfig,
    ) -> BoxFuture<'a, Result<AsrConnection, TranscriptionError>> {
        match token.provider.as_str() {
            "gemini" => self.gemini.connect(token, config),
            "openai" | "fake" => self.openai.connect(token, config),
            other => {
                let msg = format!("unsupported transcription provider: {other}");
                Box::pin(async move { Err(TranscriptionError::Config(msg)) })
            }
        }
    }
}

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

#[cfg(test)]
mod tests {
    use super::*;
    use copilot_audio_core::Channel;
    use copilot_contracts::TranscriptionLanguageMode;
    use futures_util::StreamExt;
    use tokio::net::TcpListener;
    use tokio_tungstenite::tungstenite::Message;

    fn sample_cfg() -> StreamConfig {
        StreamConfig {
            channel: Channel::System,
            language: TranscriptionLanguageMode::Auto,
            vocabulary_prompt: String::new(),
            sample_rate: 24_000,
        }
    }

    #[tokio::test]
    async fn multi_provider_rejects_unknown_provider() {
        let adapter = MultiProviderAsrAdapter::new();
        let token = TranscriptionTokenResponse {
            provider: "unknown".try_into().unwrap(),
            token: "tok".try_into().unwrap(),
            expires_at: 1_000,
            endpoint: "ws://127.0.0.1:1".try_into().unwrap(),
            model: "m".try_into().unwrap(),
            sample_rate: 24_000,
        };
        let err = match adapter.connect(&token, &sample_cfg()).await {
            Ok(_) => panic!("expected config error"),
            Err(e) => e,
        };
        assert!(matches!(err, TranscriptionError::Config(m) if m.contains("unknown")));
    }

    #[tokio::test]
    async fn multi_provider_dispatches_gemini_and_openai() {
        let adapter = MultiProviderAsrAdapter::new();

        // Gemini route sends setup frame automatically on connect
        let gem_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let gem_addr = gem_listener.local_addr().unwrap();
        let gem_srv = tokio::spawn(async move {
            let (stream, _) = gem_listener.accept().await.unwrap();
            let mut ws = tokio_tungstenite::accept_async(stream).await.unwrap();
            let first = ws.next().await.unwrap().unwrap();
            assert!(matches!(first, Message::Text(t) if t.contains("models/gemini-4-live")));
        });
        let gem_tok = TranscriptionTokenResponse {
            provider: "gemini".try_into().unwrap(),
            token: "auth_tokens/t".try_into().unwrap(),
            expires_at: 1_000,
            endpoint: format!("ws://{gem_addr}/ws").try_into().unwrap(),
            model: "gemini-4-live".try_into().unwrap(),
            sample_rate: 24_000,
        };
        let _ = adapter.connect(&gem_tok, &sample_cfg()).await.unwrap();
        gem_srv.await.unwrap();

        // OpenAI route connects without sending an initial setup frame
        let oai_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let oai_addr = oai_listener.local_addr().unwrap();
        let oai_srv = tokio::spawn(async move {
            let (stream, _) = oai_listener.accept().await.unwrap();
            let _ws = tokio_tungstenite::accept_async(stream).await.unwrap();
        });
        let oai_tok = TranscriptionTokenResponse {
            provider: "openai".try_into().unwrap(),
            token: "ek_123".try_into().unwrap(),
            expires_at: 1_000,
            endpoint: format!("ws://{oai_addr}/ws").try_into().unwrap(),
            model: "gpt-4o-transcribe".try_into().unwrap(),
            sample_rate: 24_000,
        };
        let _ = adapter.connect(&oai_tok, &sample_cfg()).await.unwrap();
        oai_srv.await.unwrap();
    }
}
