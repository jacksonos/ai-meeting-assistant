//! Configuration for the transcription engine and gateway client.

use copilot_contracts::TranscriptionLanguageMode;

/// Configuration for [`crate::TranscriptionEngine`] and [`crate::gateway_client::GatewayTokenClient`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TranscriptionConfig {
    pub gateway_url: String,
    pub auth_token: Option<String>,
    pub api_key: Option<String>,
    pub language: TranscriptionLanguageMode,
    pub vocabulary_prompt: String,
    /// Duration of each PCM16 batch sent over the ASR WebSocket.
    pub batch_ms: u32,
    /// Reconnection backoff schedule in milliseconds.
    pub reconnect_backoff_ms: Vec<u64>,
}

impl Default for TranscriptionConfig {
    fn default() -> Self {
        Self {
            gateway_url: "http://127.0.0.1:8080".to_string(),
            auth_token: None,
            api_key: None,
            language: TranscriptionLanguageMode::Auto,
            vocabulary_prompt: String::new(),
            batch_ms: 100,
            reconnect_backoff_ms: vec![250, 500, 1000, 2000, 5000],
        }
    }
}
