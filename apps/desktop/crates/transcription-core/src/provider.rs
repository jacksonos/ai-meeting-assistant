//! Provider-agnostic traits for ephemeral token issuance and ASR streaming.

use std::future::Future;
use std::pin::Pin;

use copilot_audio_core::Channel;
use copilot_contracts::{
    TranscriptionLanguageMode, TranscriptionTokenRequest, TranscriptionTokenResponse,
};

use crate::TranscriptionError;

pub type BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// Per-stream configuration passed to [`AsrAdapter::connect`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StreamConfig {
    pub channel: Channel,
    pub language: TranscriptionLanguageMode,
    pub vocabulary_prompt: String,
    pub sample_rate: u32,
}

/// Normalized raw events produced by an ASR WebSocket adapter.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AsrRawEvent {
    Delta {
        item_id: String,
        delta: String,
        language: Option<String>,
    },
    Completed {
        item_id: String,
        transcript: String,
        language: Option<String>,
    },
    SpeechStarted,
    SpeechStopped,
    /// Model answer text (full-duplex mode). `done` marks the end of the answer
    /// (`text` is then empty). Model audio is never surfaced.
    ModelText {
        text: String,
        done: bool,
    },
    Error {
        code: String,
        message: String,
        retryable: bool,
    },
}

/// Requests ephemeral ASR tokens from the gateway (`POST /v1/transcription/token`).
pub trait TokenClient: Send + Sync {
    fn request_token<'a>(
        &'a self,
        request: &'a TranscriptionTokenRequest,
    ) -> BoxFuture<'a, Result<TranscriptionTokenResponse, TranscriptionError>>;
}

/// Write half of an active ASR stream.
pub trait AsrAudioSink: Send {
    fn send_audio<'a>(
        &'a mut self,
        pcm16_le: &'a [u8],
    ) -> BoxFuture<'a, Result<(), TranscriptionError>>;

    fn commit(&mut self) -> BoxFuture<'_, Result<(), TranscriptionError>>;

    fn close(&mut self) -> BoxFuture<'_, Result<(), TranscriptionError>>;
}

/// Read half of an active ASR stream. `None` indicates clean end-of-stream.
pub trait AsrEventStream: Send {
    fn next_event(&mut self) -> BoxFuture<'_, Result<Option<AsrRawEvent>, TranscriptionError>>;
}

/// Split ASR connection returned by [`AsrAdapter::connect`].
pub struct AsrConnection {
    pub sink: Box<dyn AsrAudioSink>,
    pub events: Box<dyn AsrEventStream>,
}

/// Pluggable ASR streaming adapter (e.g., OpenAI Realtime, synthetic fake).
pub trait AsrAdapter: Send + Sync {
    fn name(&self) -> &'static str;

    fn connect<'a>(
        &'a self,
        token: &'a TranscriptionTokenResponse,
        config: &'a StreamConfig,
    ) -> BoxFuture<'a, Result<AsrConnection, TranscriptionError>>;
}
