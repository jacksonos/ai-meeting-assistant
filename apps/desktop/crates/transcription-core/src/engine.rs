//! Dual-channel [`TranscriptionEngine`]: coordinates gateway tokens, ASR
//! streams, audio batching, segment normalization, and reconnection.

use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use copilot_audio_core::engine::AudioStatus;
use copilot_audio_core::queue::FrameReceiver;
use copilot_audio_core::supervisor::ListeningState;
use copilot_audio_core::{AudioFrame, Channel};
use copilot_contracts::{
    TranscriptSegment, TranscriptSource, TranscriptionLanguageMode, TranscriptionTokenRequest,
};
use tokio::sync::{mpsc, watch};

use crate::batcher::AudioBatcher;
use crate::normalizer::SegmentNormalizer;
use crate::provider::{AsrAdapter, AsrRawEvent, StreamConfig, TokenClient};
use crate::{ChannelTranscriptionState, TranscriptionConfig, TranscriptionStatus};

type SegmentCb = Box<dyn Fn(TranscriptSegment) + Send + Sync>;
type StatusCb = Box<dyn Fn(TranscriptionStatus) + Send + Sync>;
type ModelAnswerCb = Box<dyn Fn(ModelAnswer) + Send + Sync>;

/// Incremental model answer (Gemini Live full-duplex mode).
///
/// `id` is stable for one answer; `delta` is the new text and `done` marks the end
/// (the final event has an empty `delta`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModelAnswer {
    pub session_id: String,
    pub source: TranscriptSource,
    pub id: String,
    pub delta: String,
    pub done: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct ChannelControl {
    active: bool,
    session_id: Option<String>,
    language: TranscriptionLanguageMode,
    vocabulary_prompt: String,
    generation: u64,
}

impl Default for ChannelControl {
    fn default() -> Self {
        Self {
            active: false,
            session_id: None,
            language: TranscriptionLanguageMode::Auto,
            vocabulary_prompt: String::new(),
            generation: 0,
        }
    }
}

struct SharedCallbacks {
    on_segment: Mutex<Option<SegmentCb>>,
    on_status: Mutex<Option<StatusCb>>,
    on_model_answer: Mutex<Option<ModelAnswerCb>>,
    status: Mutex<TranscriptionStatus>,
}

impl SharedCallbacks {
    fn emit_model_answer(&self, answer: ModelAnswer) {
        if let Some(cb) = self
            .on_model_answer
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .as_ref()
        {
            cb(answer);
        }
    }

    fn emit_segment(&self, seg: TranscriptSegment) {
        if let Some(cb) = self
            .on_segment
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .as_ref()
        {
            cb(seg);
        }
    }

    fn set_channel_state(&self, channel: Channel, state: ChannelTranscriptionState) {
        let updated = {
            let mut st = self.status.lock().unwrap_or_else(|e| e.into_inner());
            let slot = match channel {
                Channel::System => &mut st.system,
                Channel::Microphone => &mut st.microphone,
            };
            if *slot == state {
                return;
            }
            *slot = state;
            st.clone()
        };
        if let Some(cb) = self
            .on_status
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .as_ref()
        {
            cb(updated);
        }
    }

    fn set_session_and_settings(
        &self,
        session_id: Option<String>,
        language: TranscriptionLanguageMode,
        vocabulary_prompt: String,
    ) {
        let updated = {
            let mut st = self.status.lock().unwrap_or_else(|e| e.into_inner());
            if st.session_id == session_id
                && st.language == language
                && st.vocabulary_prompt == vocabulary_prompt
            {
                return;
            }
            st.session_id = session_id;
            st.language = language;
            st.vocabulary_prompt = vocabulary_prompt;
            st.clone()
        };
        if let Some(cb) = self
            .on_status
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .as_ref()
        {
            cb(updated);
        }
    }
}

struct EngineInner {
    session_id: Option<String>,
    last_audio: Option<AudioStatus>,
    language: TranscriptionLanguageMode,
    vocabulary_prompt: String,
    generation: u64,
}

/// Manages per-channel direct ASR streaming on a background Tokio runtime.
pub struct TranscriptionEngine {
    shared: Arc<SharedCallbacks>,
    inner: Mutex<EngineInner>,
    controls: [watch::Sender<ChannelControl>; 2],
    shutdown_tx: Option<watch::Sender<bool>>,
    thread: Option<JoinHandle<()>>,
}

fn idx(c: Channel) -> usize {
    match c {
        Channel::System => 0,
        Channel::Microphone => 1,
    }
}

fn now_epoch_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64)
}

fn to_contract_channel(channel: Channel) -> TranscriptSource {
    match channel {
        Channel::System => TranscriptSource::System,
        Channel::Microphone => TranscriptSource::Microphone,
    }
}

impl TranscriptionEngine {
    pub fn new(
        token_client: Arc<dyn TokenClient>,
        adapter: Arc<dyn AsrAdapter>,
        config: TranscriptionConfig,
        receivers: [Option<FrameReceiver>; 2],
    ) -> Self {
        let initial_status = TranscriptionStatus {
            session_id: None,
            language: config.language,
            vocabulary_prompt: config.vocabulary_prompt.clone(),
            system: ChannelTranscriptionState::Idle,
            microphone: ChannelTranscriptionState::Idle,
        };
        let shared = Arc::new(SharedCallbacks {
            on_segment: Mutex::new(None),
            on_status: Mutex::new(None),
            on_model_answer: Mutex::new(None),
            status: Mutex::new(initial_status),
        });

        let init_ctrl = ChannelControl {
            active: false,
            session_id: None,
            language: config.language,
            vocabulary_prompt: config.vocabulary_prompt.clone(),
            generation: 0,
        };
        let (sys_ctrl_tx, sys_ctrl_rx) = watch::channel(init_ctrl.clone());
        let (mic_ctrl_tx, mic_ctrl_rx) = watch::channel(init_ctrl);
        let (shutdown_tx, shutdown_rx) = watch::channel(false);

        let (sys_rx, mic_rx) = {
            let [s, m] = receivers;
            (s, m)
        };

        let initial_language = config.language;
        let initial_prompt = config.vocabulary_prompt.clone();

        let shared_rt = Arc::clone(&shared);
        let thread = std::thread::Builder::new()
            .name("transcription-runtime".into())
            .spawn(move || {
                let rt = tokio::runtime::Builder::new_multi_thread()
                    .worker_threads(2)
                    .enable_all()
                    .build()
                    .expect("build transcription tokio runtime");

                rt.block_on(async move {
                    let sys_frames = bridge_frames(Channel::System, sys_rx);
                    let mic_frames = bridge_frames(Channel::Microphone, mic_rx);

                    let sys_task = tokio::spawn(run_channel(
                        Channel::System,
                        Arc::clone(&token_client),
                        Arc::clone(&adapter),
                        config.clone(),
                        Arc::clone(&shared_rt),
                        sys_ctrl_rx,
                        sys_frames,
                        shutdown_rx.clone(),
                    ));
                    let mic_task = tokio::spawn(run_channel(
                        Channel::Microphone,
                        token_client,
                        adapter,
                        config,
                        shared_rt,
                        mic_ctrl_rx,
                        mic_frames,
                        shutdown_rx,
                    ));

                    let _ = tokio::join!(sys_task, mic_task);
                });
            })
            .expect("spawn transcription runtime thread");

        Self {
            shared,
            inner: Mutex::new(EngineInner {
                session_id: None,
                last_audio: None,
                language: initial_language,
                vocabulary_prompt: initial_prompt,
                generation: 0,
            }),
            controls: [sys_ctrl_tx, mic_ctrl_tx],
            shutdown_tx: Some(shutdown_tx),
            thread: Some(thread),
        }
    }

    /// Synchronizes transcription streams with the latest [`AudioStatus`].
    pub fn sync_audio_status(&self, audio: &AudioStatus) {
        let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        inner.last_audio = Some(audio.clone());
        match audio.listening {
            ListeningState::Idle => {
                inner.session_id = None;
            }
            ListeningState::Listening => {
                if inner.session_id.is_none() {
                    inner.session_id = Some(uuid::Uuid::new_v4().to_string());
                }
            }
            ListeningState::Paused => {
                // Keep session_id across pauses so resuming continues the same session.
            }
        }
        self.apply_controls_locked(&inner);
    }

    /// Updates language mode and technical vocabulary prompt.
    /// Reconnects active channels so the ASR session receives the new config.
    pub fn update_settings(&self, language: TranscriptionLanguageMode, vocabulary_prompt: String) {
        let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let trimmed = vocabulary_prompt.trim().to_string();
        if inner.language == language && inner.vocabulary_prompt == trimmed {
            return;
        }
        inner.language = language;
        inner.vocabulary_prompt = trimmed;
        inner.generation += 1;
        self.apply_controls_locked(&inner);
    }

    /// Forces active channels to reconnect with the current settings (e.g. after the
    /// adapter's behavior changed at runtime).
    pub fn restart_sessions(&self) {
        let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        inner.generation += 1;
        self.apply_controls_locked(&inner);
    }

    fn apply_controls_locked(&self, inner: &EngineInner) {
        let listening = inner
            .last_audio
            .as_ref()
            .is_some_and(|a| a.listening == ListeningState::Listening);
        let sys_active = listening && inner.last_audio.as_ref().is_some_and(|a| a.system.enabled);
        let mic_active = listening
            && inner
                .last_audio
                .as_ref()
                .is_some_and(|a| a.microphone.enabled);

        self.shared.set_session_and_settings(
            inner.session_id.clone(),
            inner.language,
            inner.vocabulary_prompt.clone(),
        );

        let _ = self.controls[idx(Channel::System)].send(ChannelControl {
            active: sys_active,
            session_id: inner.session_id.clone(),
            language: inner.language,
            vocabulary_prompt: inner.vocabulary_prompt.clone(),
            generation: inner.generation,
        });
        let _ = self.controls[idx(Channel::Microphone)].send(ChannelControl {
            active: mic_active,
            session_id: inner.session_id.clone(),
            language: inner.language,
            vocabulary_prompt: inner.vocabulary_prompt.clone(),
            generation: inner.generation,
        });
    }

    pub fn status(&self) -> TranscriptionStatus {
        self.shared
            .status
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    pub fn on_segment(&self, cb: SegmentCb) {
        *self
            .shared
            .on_segment
            .lock()
            .unwrap_or_else(|e| e.into_inner()) = Some(cb);
    }

    /// Registers the hook receiving model answers (only produced in full-duplex mode).
    pub fn on_model_answer(&self, cb: ModelAnswerCb) {
        *self
            .shared
            .on_model_answer
            .lock()
            .unwrap_or_else(|e| e.into_inner()) = Some(cb);
    }

    pub fn on_status(&self, cb: StatusCb) {
        *self
            .shared
            .on_status
            .lock()
            .unwrap_or_else(|e| e.into_inner()) = Some(cb);
    }

    pub fn shutdown(&mut self) {
        if let Some(tx) = self.shutdown_tx.take() {
            let _ = tx.send(true);
        }
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

impl Drop for TranscriptionEngine {
    fn drop(&mut self) {
        self.shutdown();
    }
}

fn bridge_frames(channel: Channel, rx: Option<FrameReceiver>) -> mpsc::Receiver<AudioFrame> {
    let (tx, mpsc_rx) = mpsc::channel(128);
    if let Some(frame_rx) = rx {
        let name = match channel {
            Channel::System => "transcription-rx-sys",
            Channel::Microphone => "transcription-rx-mic",
        };
        let _ = std::thread::Builder::new()
            .name(name.into())
            .spawn(move || {
                loop {
                    if tx.is_closed() {
                        break;
                    }
                    match frame_rx.recv_timeout(Duration::from_millis(50)) {
                        Ok(frame) => match tx.try_send(frame) {
                            Ok(()) | Err(mpsc::error::TrySendError::Full(_)) => {}
                            Err(mpsc::error::TrySendError::Closed(_)) => break,
                        },
                        Err(copilot_audio_core::queue::RecvTimeoutError::Timeout) => {}
                        Err(copilot_audio_core::queue::RecvTimeoutError::Disconnected) => break,
                    }
                }
            });
    }
    mpsc_rx
}

#[allow(clippy::too_many_arguments)]
async fn run_channel(
    channel: Channel,
    token_client: Arc<dyn TokenClient>,
    adapter: Arc<dyn AsrAdapter>,
    config: TranscriptionConfig,
    shared: Arc<SharedCallbacks>,
    mut ctrl_rx: watch::Receiver<ChannelControl>,
    mut frames: mpsc::Receiver<AudioFrame>,
    mut shutdown_rx: watch::Receiver<bool>,
) {
    let mut normalizer = SegmentNormalizer::new();
    let mut batcher = AudioBatcher::new(24_000, config.batch_ms);
    let mut attempt: u32 = 0;
    let mut answer_seq: u64 = 1;

    loop {
        if *shutdown_rx.borrow() {
            break;
        }
        let ctrl = ctrl_rx.borrow_and_update().clone();
        if !ctrl.active || ctrl.session_id.is_none() {
            attempt = 0;
            normalizer.reset();
            batcher.clear();
            shared.set_channel_state(channel, ChannelTranscriptionState::Idle);
            tokio::select! {
                _ = shutdown_rx.changed() => break,
                res = ctrl_rx.changed() => {
                    if res.is_err() { break; }
                }
                maybe_frame = frames.recv() => {
                    if maybe_frame.is_none() {
                        // Frame channel closed; wait for shutdown or control change.
                        tokio::select! {
                            _ = shutdown_rx.changed() => break,
                            res = ctrl_rx.changed() => {
                                if res.is_err() { break; }
                            }
                        }
                    }
                }
            }
            continue;
        }

        let session_id = ctrl.session_id.clone().unwrap();
        if attempt == 0 {
            shared.set_channel_state(channel, ChannelTranscriptionState::Connecting);
        } else {
            shared.set_channel_state(channel, ChannelTranscriptionState::Reconnecting { attempt });
        }

        let token_req = TranscriptionTokenRequest {
            session_id: session_id
                .as_str()
                .try_into()
                .expect("non-empty session_id"),
            channel: to_contract_channel(channel),
            language: Some(ctrl.language),
            prompt: (!ctrl.vocabulary_prompt.is_empty()).then(|| ctrl.vocabulary_prompt.clone()),
        };

        let token = tokio::select! {
            _ = shutdown_rx.changed() => break,
            _ = ctrl_rx.changed() => continue,
            res = token_client.request_token(&token_req) => match res {
                Ok(t) => t,
                Err(err) => {
                    if !err.is_retryable() {
                        shared.set_channel_state(
                            channel,
                            ChannelTranscriptionState::Error { message: err.to_string() },
                        );
                        if wait_for_control_change(&mut ctrl_rx, &mut shutdown_rx, &mut frames).await {
                            break;
                        }
                        attempt = 0;
                        continue;
                    }
                    attempt += 1;
                    if sleep_backoff(&config.reconnect_backoff_ms, attempt, &mut ctrl_rx, &mut shutdown_rx, &mut frames).await {
                        break;
                    }
                    continue;
                }
            }
        };

        let stream_cfg = StreamConfig {
            channel,
            language: ctrl.language,
            vocabulary_prompt: ctrl.vocabulary_prompt.clone(),
            sample_rate: token.sample_rate as u32,
        };

        let mut conn = tokio::select! {
            _ = shutdown_rx.changed() => break,
            _ = ctrl_rx.changed() => continue,
            res = adapter.connect(&token, &stream_cfg) => match res {
                Ok(c) => c,
                Err(err) => {
                    if !err.is_retryable() {
                        shared.set_channel_state(
                            channel,
                            ChannelTranscriptionState::Error { message: err.to_string() },
                        );
                        if wait_for_control_change(&mut ctrl_rx, &mut shutdown_rx, &mut frames).await {
                            break;
                        }
                        attempt = 0;
                        continue;
                    }
                    attempt += 1;
                    if sleep_backoff(&config.reconnect_backoff_ms, attempt, &mut ctrl_rx, &mut shutdown_rx, &mut frames).await {
                        break;
                    }
                    continue;
                }
            }
        };

        attempt = 0;
        batcher.clear();
        shared.set_channel_state(channel, ChannelTranscriptionState::Streaming);

        let mut reconnect_needed = false;
        let mut fatal_error: Option<String> = None;

        loop {
            tokio::select! {
                _ = shutdown_rx.changed() => {
                    if let Some(tail) = batcher.flush() {
                        let _ = conn.sink.send_audio(&tail).await;
                    }
                    let _ = conn.sink.commit().await;
                    let _ = conn.sink.close().await;
                    return;
                }
                res = ctrl_rx.changed() => {
                    if let Some(tail) = batcher.flush() {
                        let _ = conn.sink.send_audio(&tail).await;
                    }
                    let _ = conn.sink.commit().await;
                    let _ = conn.sink.close().await;
                    if res.is_err() { return; }
                    break;
                }
                maybe_frame = frames.recv() => {
                    let Some(frame) = maybe_frame else {
                        break;
                    };
                    for chunk in batcher.push(&frame) {
                        if let Err(err) = conn.sink.send_audio(&chunk).await {
                            if err.is_retryable() {
                                reconnect_needed = true;
                            } else {
                                fatal_error = Some(err.to_string());
                            }
                            break;
                        }
                    }
                    if reconnect_needed || fatal_error.is_some() {
                        let _ = conn.sink.close().await;
                        break;
                    }
                }
                ev_res = conn.events.next_event() => {
                    match ev_res {
                        Ok(Some(AsrRawEvent::Error { message, retryable, .. })) => {
                            if retryable {
                                reconnect_needed = true;
                            } else {
                                fatal_error = Some(message);
                            }
                            let _ = conn.sink.close().await;
                            break;
                        }
                        Ok(Some(AsrRawEvent::ModelText { text, done })) => {
                            let prefix = match channel {
                                Channel::System => "system",
                                Channel::Microphone => "microphone",
                            };
                            shared.emit_model_answer(ModelAnswer {
                                session_id: session_id.clone(),
                                source: to_contract_channel(channel),
                                id: format!("{prefix}:answer-{answer_seq}"),
                                delta: text,
                                done,
                            });
                            if done {
                                answer_seq += 1;
                            }
                        }
                        Ok(Some(raw)) => {
                            if let Some(seg) = normalizer.apply(&session_id, channel, raw, now_epoch_ms()) {
                                shared.emit_segment(seg);
                            }
                        }
                        Ok(None) => {
                            reconnect_needed = true;
                            let _ = conn.sink.close().await;
                            break;
                        }
                        Err(err) => {
                            if err.is_retryable() {
                                reconnect_needed = true;
                            } else {
                                fatal_error = Some(err.to_string());
                            }
                            let _ = conn.sink.close().await;
                            break;
                        }
                    }
                }
            }
        }

        if let Some(message) = fatal_error {
            shared.set_channel_state(channel, ChannelTranscriptionState::Error { message });
            if wait_for_control_change(&mut ctrl_rx, &mut shutdown_rx, &mut frames).await {
                break;
            }
            attempt = 0;
        } else if reconnect_needed {
            attempt += 1;
            if sleep_backoff(
                &config.reconnect_backoff_ms,
                attempt,
                &mut ctrl_rx,
                &mut shutdown_rx,
                &mut frames,
            )
            .await
            {
                break;
            }
        }
    }
}

async fn wait_for_control_change(
    ctrl_rx: &mut watch::Receiver<ChannelControl>,
    shutdown_rx: &mut watch::Receiver<bool>,
    frames: &mut mpsc::Receiver<AudioFrame>,
) -> bool {
    loop {
        tokio::select! {
            _ = shutdown_rx.changed() => return true,
            res = ctrl_rx.changed() => return res.is_err(),
            _ = frames.recv() => {}
        }
    }
}

async fn sleep_backoff(
    schedule: &[u64],
    attempt: u32,
    ctrl_rx: &mut watch::Receiver<ChannelControl>,
    shutdown_rx: &mut watch::Receiver<bool>,
    frames: &mut mpsc::Receiver<AudioFrame>,
) -> bool {
    let idx = ((attempt as usize).saturating_sub(1)).min(schedule.len().saturating_sub(1));
    let ms = schedule.get(idx).copied().unwrap_or(500);
    let sleep = tokio::time::sleep(Duration::from_millis(ms));
    tokio::pin!(sleep);
    loop {
        tokio::select! {
            _ = shutdown_rx.changed() => return true,
            res = ctrl_rx.changed() => return res.is_err(),
            _ = &mut sleep => return false,
            _ = frames.recv() => {}
        }
    }
}

#[cfg(all(test, feature = "testing"))]
mod tests {
    use super::*;
    use crate::TranscriptionError;
    use crate::testing::{FakeAsrAdapter, FakeTokenClient};
    use copilot_audio_core::queue::{FrameSender, frame_queue};
    use copilot_audio_core::supervisor::ChannelStatus;
    use copilot_contracts::TranscriptStatus;
    use std::time::Instant;

    fn audio_status(
        listening: ListeningState,
        sys_enabled: bool,
        mic_enabled: bool,
    ) -> AudioStatus {
        AudioStatus {
            listening,
            system: ChannelStatus {
                enabled: sys_enabled,
                state: copilot_audio_core::supervisor::ChannelState::Idle,
                device: None,
                fallback: false,
            },
            microphone: ChannelStatus {
                enabled: mic_enabled,
                state: copilot_audio_core::supervisor::ChannelState::Idle,
                device: None,
                fallback: false,
            },
            echo_suspected: false,
        }
    }

    fn wait_until(f: impl Fn() -> bool) -> bool {
        let end = Instant::now() + Duration::from_secs(3);
        while Instant::now() < end {
            if f() {
                return true;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        f()
    }

    fn test_frame(channel: Channel) -> AudioFrame {
        AudioFrame {
            channel,
            seq: 1,
            captured_at_ns: 0,
            sample_rate: 24_000,
            samples: vec![500_i16; 480].into_boxed_slice(),
            speech: true,
            discontinuity: false,
        }
    }

    fn setup() -> (
        TranscriptionEngine,
        Arc<FakeTokenClient>,
        crate::testing::FakeAsrHandle,
        FrameSender,
        FrameSender,
    ) {
        let token_client = Arc::new(FakeTokenClient::new());
        let adapter = Arc::new(FakeAsrAdapter::new());
        let handle = adapter.handle();
        let (s_tx, s_rx) = frame_queue(32);
        let (m_tx, m_rx) = frame_queue(32);
        let cfg = TranscriptionConfig {
            reconnect_backoff_ms: vec![20, 40],
            ..TranscriptionConfig::default()
        };
        let engine =
            TranscriptionEngine::new(token_client.clone(), adapter, cfg, [Some(s_rx), Some(m_rx)]);
        (engine, token_client, handle, s_tx, m_tx)
    }

    #[test]
    fn nothing_connects_before_listening() {
        let (engine, tokens, handle, _s_tx, _m_tx) = setup();
        std::thread::sleep(Duration::from_millis(80));
        assert_eq!(tokens.requests().len(), 0);
        assert_eq!(handle.connect_count(Channel::System), 0);
        assert_eq!(handle.connect_count(Channel::Microphone), 0);
        assert_eq!(engine.status().system, ChannelTranscriptionState::Idle);
    }

    #[test]
    fn dual_channel_streams_and_updates_partial_to_final_in_place() {
        let (engine, _tokens, handle, s_tx, m_tx) = setup();
        let segments = Arc::new(Mutex::new(Vec::<TranscriptSegment>::new()));
        let segs_cb = Arc::clone(&segments);
        engine.on_segment(Box::new(move |seg| {
            segs_cb.lock().unwrap().push(seg);
        }));

        engine.sync_audio_status(&audio_status(ListeningState::Listening, true, true));
        assert!(wait_until(|| {
            handle.connect_count(Channel::System) == 1
                && handle.connect_count(Channel::Microphone) == 1
        }));

        // 5 frames * 20 ms = 100 ms -> 4800 bytes
        for _ in 0..5 {
            s_tx.send(test_frame(Channel::System));
            m_tx.send(test_frame(Channel::Microphone));
        }
        assert!(wait_until(|| {
            handle.audio_bytes(Channel::System) >= 4800
                && handle.audio_bytes(Channel::Microphone) >= 4800
        }));

        handle.push_event(
            Channel::System,
            AsrRawEvent::Delta {
                item_id: "i1".into(),
                delta: "Hello ".into(),
                language: Some("en".into()),
            },
        );
        handle.push_event(
            Channel::System,
            AsrRawEvent::Completed {
                item_id: "i1".into(),
                transcript: "Hello world".into(),
                language: Some("en".into()),
            },
        );
        handle.push_event(
            Channel::Microphone,
            AsrRawEvent::Completed {
                item_id: "i1".into(),
                transcript: "Hola equipo".into(),
                language: Some("es".into()),
            },
        );

        assert!(wait_until(|| segments.lock().unwrap().len() == 3));
        let got = segments.lock().unwrap().clone();
        let sys_segs: Vec<_> = got
            .iter()
            .filter(|s| s.source == TranscriptSource::System)
            .collect();
        let mic_segs: Vec<_> = got
            .iter()
            .filter(|s| s.source == TranscriptSource::Microphone)
            .collect();
        assert_eq!(sys_segs.len(), 2);
        assert_eq!(&*sys_segs[0].id, "system:i1");
        assert_eq!(sys_segs[0].status, TranscriptStatus::Partial);
        assert_eq!(&*sys_segs[1].id, "system:i1");
        assert_eq!(sys_segs[1].status, TranscriptStatus::Final);
        assert_eq!(sys_segs[1].text, "Hello world");

        assert_eq!(mic_segs.len(), 1);
        assert_eq!(&*mic_segs[0].id, "microphone:i1");
        assert_eq!(mic_segs[0].language.as_deref(), Some("es"));
    }

    #[test]
    fn pause_preserves_session_and_settings_update_reconnects() {
        let (engine, tokens, handle, _s_tx, _m_tx) = setup();
        engine.sync_audio_status(&audio_status(ListeningState::Listening, true, false));
        assert!(wait_until(|| handle.connect_count(Channel::System) == 1));
        let first_session = engine.status().session_id.unwrap();

        engine.sync_audio_status(&audio_status(ListeningState::Paused, true, false));
        assert!(wait_until(|| {
            engine.status().system == ChannelTranscriptionState::Idle
                && handle.commits(Channel::System) == 1
        }));
        assert_eq!(
            engine.status().session_id.as_deref(),
            Some(first_session.as_str())
        );

        engine.sync_audio_status(&audio_status(ListeningState::Listening, true, false));
        assert!(wait_until(|| handle.connect_count(Channel::System) == 2));
        assert_eq!(*tokens.requests()[1].session_id, first_session);

        engine.update_settings(TranscriptionLanguageMode::Es, "Kubernetes, Fastify".into());
        assert!(wait_until(|| handle.connect_count(Channel::System) == 3));
        let last_req = tokens.requests().last().unwrap().clone();
        assert_eq!(last_req.language, Some(TranscriptionLanguageMode::Es));
        assert_eq!(last_req.prompt.as_deref(), Some("Kubernetes, Fastify"));

        engine.sync_audio_status(&audio_status(ListeningState::Idle, true, false));
        assert!(wait_until(|| engine.status().session_id.is_none()));
    }

    #[test]
    fn model_text_events_are_emitted_as_model_answers() {
        let (engine, _tokens, handle, _s_tx, _m_tx) = setup();
        let answers = Arc::new(Mutex::new(Vec::<ModelAnswer>::new()));
        let answers_cb = Arc::clone(&answers);
        engine.on_model_answer(Box::new(move |a| {
            answers_cb.lock().unwrap().push(a);
        }));
        let segments = Arc::new(Mutex::new(Vec::<TranscriptSegment>::new()));
        let segs_cb = Arc::clone(&segments);
        engine.on_segment(Box::new(move |s| segs_cb.lock().unwrap().push(s)));

        engine.sync_audio_status(&audio_status(ListeningState::Listening, true, false));
        assert!(wait_until(|| handle.connect_count(Channel::System) == 1));

        for (text, done) in [
            ("Di que ", false),
            ("si", false),
            ("", true),
            ("otra", false),
        ] {
            handle.push_event(
                Channel::System,
                AsrRawEvent::ModelText {
                    text: text.into(),
                    done,
                },
            );
        }
        assert!(wait_until(|| answers.lock().unwrap().len() == 4));

        let got = answers.lock().unwrap().clone();
        assert_eq!(got[0].delta, "Di que ");
        assert_eq!(got[1].delta, "si");
        assert!(got[2].done);
        assert_eq!(got[0].id, got[2].id);
        assert_ne!(got[2].id, got[3].id);
        assert_eq!(got[0].source, TranscriptSource::System);
        assert!(segments.lock().unwrap().is_empty());
    }

    #[test]
    fn disconnect_triggers_reconnect_with_fresh_token() {
        let (engine, tokens, handle, _s_tx, _m_tx) = setup();
        engine.sync_audio_status(&audio_status(ListeningState::Listening, true, false));
        assert!(wait_until(|| handle.connect_count(Channel::System) == 1));

        handle.disconnect(
            Channel::System,
            Some(TranscriptionError::Transport("dropped".into())),
        );

        assert!(wait_until(|| {
            handle.connect_count(Channel::System) == 2 && tokens.requests().len() >= 2
        }));
        assert!(wait_until(|| {
            engine.status().system == ChannelTranscriptionState::Streaming
        }));
    }
}
