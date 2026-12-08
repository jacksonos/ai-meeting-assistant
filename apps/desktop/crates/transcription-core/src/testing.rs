//! Test doubles and synthetic ASR adapter (`feature = "testing"`).

use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

use copilot_audio_core::Channel;
use copilot_contracts::{
    TranscriptionLanguageMode, TranscriptionTokenRequest, TranscriptionTokenResponse,
};
use tokio::sync::{Notify, mpsc};

use crate::TranscriptionError;
use crate::provider::{
    AsrAdapter, AsrAudioSink, AsrConnection, AsrEventStream, AsrRawEvent, BoxFuture, StreamConfig,
    TokenClient,
};

#[derive(Debug, Clone)]
pub struct RecordedTokenRequest {
    pub request: TranscriptionTokenRequest,
}

/// In-memory fake [`TokenClient`] for tests and synthetic runs.
pub struct FakeTokenClient {
    requests: Mutex<Vec<TranscriptionTokenRequest>>,
    next_error: Mutex<Option<TranscriptionError>>,
}

impl Default for FakeTokenClient {
    fn default() -> Self {
        Self::new()
    }
}

impl FakeTokenClient {
    pub fn new() -> Self {
        Self {
            requests: Mutex::new(Vec::new()),
            next_error: Mutex::new(None),
        }
    }

    pub fn fail_next(&self, err: TranscriptionError) {
        *self.next_error.lock().unwrap_or_else(|e| e.into_inner()) = Some(err);
    }

    pub fn requests(&self) -> Vec<TranscriptionTokenRequest> {
        self.requests
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }
}

impl TokenClient for FakeTokenClient {
    fn request_token<'a>(
        &'a self,
        request: &'a TranscriptionTokenRequest,
    ) -> BoxFuture<'a, Result<TranscriptionTokenResponse, TranscriptionError>> {
        Box::pin(async move {
            self.requests
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .push(request.clone());
            if let Some(err) = self
                .next_error
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .take()
            {
                return Err(err);
            }
            let tok = format!("ek_fake_{}", self.requests().len());
            Ok(TranscriptionTokenResponse {
                provider: "fake".try_into().unwrap(),
                token: tok.as_str().try_into().unwrap(),
                expires_at: 2_000_000_000_000,
                endpoint: "wss://fake.asr.local/v1/realtime".try_into().unwrap(),
                model: "gpt-4o-transcribe".try_into().unwrap(),
                sample_rate: 24_000,
            })
        })
    }
}

#[derive(Debug, Default)]
struct ChannelFakeState {
    connect_count: usize,
    last_config: Option<StreamConfig>,
    audio_bytes: usize,
    commits: usize,
    event_tx: Option<mpsc::UnboundedSender<Result<Option<AsrRawEvent>, TranscriptionError>>>,
}

#[derive(Debug, Default)]
struct FakeShared {
    channels: [Mutex<ChannelFakeState>; 2],
    notify: Notify,
}

fn ch_idx(c: Channel) -> usize {
    match c {
        Channel::System => 0,
        Channel::Microphone => 1,
    }
}

/// Control handle for [`FakeAsrAdapter`].
#[derive(Clone)]
pub struct FakeAsrHandle {
    shared: Arc<FakeShared>,
}

impl FakeAsrHandle {
    pub fn connect_count(&self, channel: Channel) -> usize {
        self.shared.channels[ch_idx(channel)]
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .connect_count
    }

    pub fn audio_bytes(&self, channel: Channel) -> usize {
        self.shared.channels[ch_idx(channel)]
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .audio_bytes
    }

    pub fn commits(&self, channel: Channel) -> usize {
        self.shared.channels[ch_idx(channel)]
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .commits
    }

    pub fn last_config(&self, channel: Channel) -> Option<StreamConfig> {
        self.shared.channels[ch_idx(channel)]
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .last_config
            .clone()
    }

    pub fn push_event(&self, channel: Channel, event: AsrRawEvent) {
        if let Some(tx) = self.shared.channels[ch_idx(channel)]
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .event_tx
            .as_ref()
        {
            let _ = tx.send(Ok(Some(event)));
        }
    }

    pub fn disconnect(&self, channel: Channel, err: Option<TranscriptionError>) {
        if let Some(tx) = self.shared.channels[ch_idx(channel)]
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .event_tx
            .take()
        {
            let _ = tx.send(match err {
                Some(e) => Err(e),
                None => Ok(None),
            });
        }
    }
}

/// Controllable fake [`AsrAdapter`] for unit/integration tests.
pub struct FakeAsrAdapter {
    shared: Arc<FakeShared>,
}

impl Default for FakeAsrAdapter {
    fn default() -> Self {
        Self::new()
    }
}

impl FakeAsrAdapter {
    pub fn new() -> Self {
        Self {
            shared: Arc::new(FakeShared::default()),
        }
    }

    pub fn handle(&self) -> FakeAsrHandle {
        FakeAsrHandle {
            shared: Arc::clone(&self.shared),
        }
    }
}

struct FakeSink {
    channel: Channel,
    shared: Arc<FakeShared>,
}

impl AsrAudioSink for FakeSink {
    fn send_audio<'a>(
        &'a mut self,
        pcm16_le: &'a [u8],
    ) -> BoxFuture<'a, Result<(), TranscriptionError>> {
        Box::pin(async move {
            self.shared.channels[ch_idx(self.channel)]
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .audio_bytes += pcm16_le.len();
            self.shared.notify.notify_waiters();
            Ok(())
        })
    }

    fn commit(&mut self) -> BoxFuture<'_, Result<(), TranscriptionError>> {
        Box::pin(async move {
            self.shared.channels[ch_idx(self.channel)]
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .commits += 1;
            Ok(())
        })
    }

    fn close(&mut self) -> BoxFuture<'_, Result<(), TranscriptionError>> {
        Box::pin(async move {
            self.shared.channels[ch_idx(self.channel)]
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .event_tx = None;
            Ok(())
        })
    }
}

struct FakeStream {
    rx: mpsc::UnboundedReceiver<Result<Option<AsrRawEvent>, TranscriptionError>>,
}

impl AsrEventStream for FakeStream {
    fn next_event(&mut self) -> BoxFuture<'_, Result<Option<AsrRawEvent>, TranscriptionError>> {
        Box::pin(async move {
            match self.rx.recv().await {
                Some(res) => res,
                None => Ok(None),
            }
        })
    }
}

impl AsrAdapter for FakeAsrAdapter {
    fn name(&self) -> &'static str {
        "fake-asr"
    }

    fn connect<'a>(
        &'a self,
        _token: &'a TranscriptionTokenResponse,
        config: &'a StreamConfig,
    ) -> BoxFuture<'a, Result<AsrConnection, TranscriptionError>> {
        Box::pin(async move {
            let (tx, rx) = mpsc::unbounded_channel();
            {
                let mut st = self.shared.channels[ch_idx(config.channel)]
                    .lock()
                    .unwrap_or_else(|e| e.into_inner());
                st.connect_count += 1;
                st.last_config = Some(config.clone());
                st.event_tx = Some(tx);
            }
            self.shared.notify.notify_waiters();
            Ok(AsrConnection {
                sink: Box::new(FakeSink {
                    channel: config.channel,
                    shared: Arc::clone(&self.shared),
                }),
                events: Box::new(FakeStream { rx }),
            })
        })
    }
}

/// Synthetic ASR adapter used in `COPILOT_TRANSCRIPTION_BACKEND=synthetic` dev runs.
/// Emits realistic bilingual ES/EN partial -> final segments as audio batches arrive.
#[derive(Debug, Default)]
pub struct SyntheticAsrAdapter;

impl SyntheticAsrAdapter {
    pub fn new() -> Self {
        Self
    }
}

struct SyntheticState {
    channel: Channel,
    language: TranscriptionLanguageMode,
    batches: usize,
    turn: usize,
    pending: VecDeque<AsrRawEvent>,
}

struct SyntheticShared {
    inner: Mutex<SyntheticState>,
    notify: Notify,
}

struct SyntheticSink {
    shared: Arc<SyntheticShared>,
}

impl AsrAudioSink for SyntheticSink {
    fn send_audio<'a>(
        &'a mut self,
        pcm16_le: &'a [u8],
    ) -> BoxFuture<'a, Result<(), TranscriptionError>> {
        Box::pin(async move {
            if pcm16_le.is_empty() {
                return Ok(());
            }
            let mut st = self.shared.inner.lock().unwrap_or_else(|e| e.into_inner());
            st.batches += 1;
            let phase = st.batches % 12;
            let turn = st.turn;
            let item_id = format!("syn_{turn}");
            let lang = match st.language {
                TranscriptionLanguageMode::Es => Some("es".to_string()),
                TranscriptionLanguageMode::En => Some("en".to_string()),
                TranscriptionLanguageMode::Auto => {
                    Some(if turn.is_multiple_of(2) { "es" } else { "en" }.to_string())
                }
            };
            let (p1, p2, full) = match (st.channel, lang.as_deref()) {
                (Channel::System, Some("es")) => (
                    "¿Podemos revisar ",
                    "el presupuesto de latencia?",
                    "¿Podemos revisar el presupuesto de latencia?",
                ),
                (Channel::System, _) => (
                    "Could we review ",
                    "the latency budget for Q3?",
                    "Could we review the latency budget for Q3?",
                ),
                (Channel::Microphone, Some("es")) => (
                    "Sí, ahora mismo ",
                    "estamos por debajo de 2 segundos.",
                    "Sí, ahora mismo estamos por debajo de 2 segundos.",
                ),
                (Channel::Microphone, _) => (
                    "Yes, we are ",
                    "currently under two seconds P95.",
                    "Yes, we are currently under two seconds P95.",
                ),
            };
            if phase == 4 {
                st.pending.push_back(AsrRawEvent::Delta {
                    item_id,
                    delta: p1.into(),
                    language: lang,
                });
                self.shared.notify.notify_one();
            } else if phase == 8 {
                st.pending.push_back(AsrRawEvent::Delta {
                    item_id,
                    delta: p2.into(),
                    language: lang,
                });
                self.shared.notify.notify_one();
            } else if phase == 0 {
                st.pending.push_back(AsrRawEvent::Completed {
                    item_id,
                    transcript: full.into(),
                    language: lang,
                });
                st.turn += 1;
                self.shared.notify.notify_one();
            }
            Ok(())
        })
    }

    fn commit(&mut self) -> BoxFuture<'_, Result<(), TranscriptionError>> {
        Box::pin(async move { Ok(()) })
    }

    fn close(&mut self) -> BoxFuture<'_, Result<(), TranscriptionError>> {
        Box::pin(async move {
            self.shared.notify.notify_one();
            Ok(())
        })
    }
}

struct SyntheticStream {
    shared: Arc<SyntheticShared>,
}

impl AsrEventStream for SyntheticStream {
    fn next_event(&mut self) -> BoxFuture<'_, Result<Option<AsrRawEvent>, TranscriptionError>> {
        Box::pin(async move {
            loop {
                if let Some(ev) = self
                    .shared
                    .inner
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .pending
                    .pop_front()
                {
                    return Ok(Some(ev));
                }
                self.shared.notify.notified().await;
            }
        })
    }
}

impl AsrAdapter for SyntheticAsrAdapter {
    fn name(&self) -> &'static str {
        "synthetic-asr"
    }

    fn connect<'a>(
        &'a self,
        _token: &'a TranscriptionTokenResponse,
        config: &'a StreamConfig,
    ) -> BoxFuture<'a, Result<AsrConnection, TranscriptionError>> {
        Box::pin(async move {
            let shared = Arc::new(SyntheticShared {
                inner: Mutex::new(SyntheticState {
                    channel: config.channel,
                    language: config.language,
                    batches: 0,
                    turn: 1,
                    pending: VecDeque::new(),
                }),
                notify: Notify::new(),
            });
            Ok(AsrConnection {
                sink: Box::new(SyntheticSink {
                    shared: Arc::clone(&shared),
                }),
                events: Box::new(SyntheticStream { shared }),
            })
        })
    }
}
