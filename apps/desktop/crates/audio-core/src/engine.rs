//! `AudioEngine`: owns the supervisor thread that runs the pure reducer
//! ([`crate::supervisor`]) and executes its actions against a [`CaptureBackend`].
//!
//! # Threading
//!
//! * The caller thread only sends messages over a crossbeam channel; nothing
//!   blocks except [`AudioEngine::list_devices`] (bounded wait) and
//!   [`AudioEngine::shutdown`] (joins the thread).
//! * The supervisor thread owns the backend, the streams and the reducer
//!   state, schedules timers, evaluates echo (~1 Hz) and emits levels.
//! * Each backend capture thread runs the channel pipeline through its
//!   [`CaptureSink`]. The sink checks a per-stream atomic that the supervisor
//!   clears before closing the stream, so no frame is pushed after a pause or
//!   stop command has been processed.
//!
//! Frame queues are created once per channel and survive stream reopenings.
//! Status and level callbacks run on the supervisor thread: keep them short.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use crossbeam_channel::{Receiver, Sender};
use serde::Serialize;

use crate::backend::{CaptureBackend, CaptureSink, CaptureStream, EventSink};
use crate::echo::EchoDetector;
use crate::meter::{ChannelMeter, MeterSnapshot};
use crate::pipeline::ChannelPipeline;
use crate::queue::{FrameReceiver, FrameSender, frame_queue};
use crate::supervisor::{Action, ChannelStatus, Input, ListeningState, State, TimerId, step};
use crate::vad::EnergyVad;
use crate::{
    AudioError, Channel, DeviceInfo, DeviceSelection, EngineCommand, EngineEvent, OutputFormat,
};

/// Interval between echo evaluations.
const ECHO_INTERVAL: Duration = Duration::from_secs(1);
/// Longest a `list_devices` call waits for the supervisor thread.
const LIST_DEVICES_TIMEOUT: Duration = Duration::from_secs(5);

/// Engine configuration.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EngineConfig {
    pub output: OutputFormat,
    /// Capacity of each channel's frame queue (100 frames of 20 ms = 2 s).
    pub queue_capacity_frames: usize,
    /// Period of the levels callback while Listening.
    pub level_interval: Duration,
}

impl Default for EngineConfig {
    fn default() -> Self {
        Self {
            output: OutputFormat::default(),
            queue_capacity_frames: 100,
            level_interval: Duration::from_secs_f64(1.0 / 15.0),
        }
    }
}

/// Engine status sent to the UI.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AudioStatus {
    pub listening: ListeningState,
    pub system: ChannelStatus,
    pub microphone: ChannelStatus,
    pub echo_suspected: bool,
}

/// Meter levels sent to the UI.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AudioLevels {
    pub system: MeterSnapshot,
    pub microphone: MeterSnapshot,
    pub echo_suspected: bool,
}

type StatusCb = Box<dyn Fn(AudioStatus) + Send>;
type LevelsCb = Box<dyn Fn(AudioLevels) + Send>;

enum Msg {
    Event(EngineEvent),
    /// Error from a capture stream, tagged with the generation it was opened
    /// under so errors of already replaced streams can be ignored.
    StreamError {
        channel: Channel,
        generation: u64,
        error: AudioError,
    },
    TogglePaused,
    ListDevices(Sender<Result<Vec<DeviceInfo>, AudioError>>),
    OnStatus(StatusCb),
    OnLevels(LevelsCb),
    Shutdown,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

fn idx(c: Channel) -> usize {
    match c {
        Channel::System => 0,
        Channel::Microphone => 1,
    }
}

struct Shared {
    status: Mutex<AudioStatus>,
    meters: [Arc<ChannelMeter>; 2],
    echo: AtomicBool,
}

impl Shared {
    fn levels(&self) -> AudioLevels {
        AudioLevels {
            system: self.meters[0].snapshot(),
            microphone: self.meters[1].snapshot(),
            echo_suspected: self.echo.load(Ordering::Relaxed),
        }
    }
}

/// Handle to the audio engine. Dropping it shuts the engine down.
pub struct AudioEngine {
    tx: Sender<Msg>,
    shared: Arc<Shared>,
    receivers: Mutex<[Option<FrameReceiver>; 2]>,
    thread: Option<JoinHandle<()>>,
}

impl AudioEngine {
    /// Creates the engine and its supervisor thread. Nothing is opened until
    /// [`start_listening`](Self::start_listening) (ADR-016).
    pub fn new(backend: Box<dyn CaptureBackend>, config: EngineConfig) -> Self {
        let (tx, rx) = crossbeam_channel::unbounded();
        let (s_tx, s_rx) = frame_queue(config.queue_capacity_frames);
        let (m_tx, m_rx) = frame_queue(config.queue_capacity_frames);
        let shared = Arc::new(Shared {
            status: Mutex::new(status_of(&State::new(), false)),
            meters: [Arc::new(ChannelMeter::new()), Arc::new(ChannelMeter::new())],
            echo: AtomicBool::new(false),
        });
        let worker = Worker {
            backend,
            config,
            state: State::new(),
            shared: Arc::clone(&shared),
            events: tx.clone(),
            senders: [s_tx, m_tx],
            reported_drops: [0; 2],
            slots: [Arc::new(Mutex::new(None)), Arc::new(Mutex::new(None))],
            streams: [None, None],
            echo: Arc::new(Mutex::new(EchoDetector::default())),
            timers: Vec::new(),
            on_status: None,
            on_levels: None,
            last_status: status_of(&State::new(), false),
            next_levels: None,
            next_echo: None,
            next_generation: 1,
        };
        let thread = std::thread::Builder::new()
            .name("audio-supervisor".into())
            .spawn(move || worker.run(rx))
            .expect("spawn audio supervisor thread");
        Self {
            tx,
            shared,
            receivers: Mutex::new([Some(s_rx), Some(m_rx)]),
            thread: Some(thread),
        }
    }

    fn command(&self, c: EngineCommand) {
        let _ = self.tx.send(Msg::Event(EngineEvent::Command(c)));
    }

    /// Opens the enabled channels. Ignored unless Idle.
    pub fn start_listening(&self) {
        self.command(EngineCommand::StartListening);
    }

    /// Closes all streams and returns to Idle.
    pub fn stop_listening(&self) {
        self.command(EngineCommand::StopListening);
    }

    /// Pauses (closes streams) or resumes (opens fresh ones). Ignored when Idle.
    pub fn set_paused(&self, paused: bool) {
        self.command(EngineCommand::SetPaused(paused));
    }

    /// Flips Listening <-> Paused atomically on the supervisor thread.
    pub fn toggle_paused(&self) {
        let _ = self.tx.send(Msg::TogglePaused);
    }

    pub fn set_channel_enabled(&self, channel: Channel, enabled: bool) {
        self.command(EngineCommand::SetChannelEnabled { channel, enabled });
    }

    pub fn select_device(&self, channel: Channel, selection: DeviceSelection) {
        self.command(EngineCommand::SelectDevice { channel, selection });
    }

    /// Lists devices through the backend. Blocks the caller until the
    /// supervisor thread answers (at most 5 s, then `AudioError::Backend`).
    pub fn list_devices(&self) -> Result<Vec<DeviceInfo>, AudioError> {
        let (rtx, rrx) = crossbeam_channel::bounded(1);
        self.tx
            .send(Msg::ListDevices(rtx))
            .map_err(|_| AudioError::InvalidState("engine is shut down".into()))?;
        rrx.recv_timeout(LIST_DEVICES_TIMEOUT)
            .map_err(|_| AudioError::Backend("list_devices timed out".into()))?
    }

    /// Takes the frame receiver of `channel`. There is one consumer per
    /// channel, so this returns `None` once it has been taken. The queue
    /// survives pauses, device switches and reconnections.
    pub fn subscribe(&self, channel: Channel) -> Option<FrameReceiver> {
        lock(&self.receivers)[idx(channel)].take()
    }

    /// Last status published by the supervisor (commands apply asynchronously).
    pub fn status(&self) -> AudioStatus {
        lock(&self.shared.status).clone()
    }

    /// Current meter snapshot.
    pub fn levels(&self) -> AudioLevels {
        self.shared.levels()
    }

    /// Registers the status callback (called only on change, on the supervisor
    /// thread). Replaces any previous callback.
    pub fn on_status(&self, cb: Box<dyn Fn(AudioStatus) + Send>) {
        let _ = self.tx.send(Msg::OnStatus(cb));
    }

    /// Registers the levels callback (every `level_interval` while Listening,
    /// on the supervisor thread). Replaces any previous callback.
    pub fn on_levels(&self, cb: Box<dyn Fn(AudioLevels) + Send>) {
        let _ = self.tx.send(Msg::OnLevels(cb));
    }

    /// Stops all streams and joins the supervisor thread. Idempotent.
    pub fn shutdown(&mut self) {
        if let Some(t) = self.thread.take() {
            let _ = self.tx.send(Msg::Shutdown);
            let _ = t.join();
        }
    }
}

impl Drop for AudioEngine {
    fn drop(&mut self) {
        self.shutdown();
    }
}

fn status_of(state: &State, echo: bool) -> AudioStatus {
    AudioStatus {
        listening: state.listening(),
        system: state.channel_status(Channel::System),
        microphone: state.channel_status(Channel::Microphone),
        echo_suspected: echo,
    }
}

type Slot = Arc<Mutex<Option<ChannelPipeline>>>;

struct EngineSink {
    channel: Channel,
    active: Arc<AtomicBool>,
    slot: Slot,
    events: Sender<Msg>,
    generation: u64,
}

impl CaptureSink for EngineSink {
    fn data(&mut self, bytes: &[u8], captured_at_ns: u64) {
        if !self.active.load(Ordering::SeqCst) {
            return;
        }
        if let Some(p) = lock(&self.slot).as_mut() {
            p.push(bytes, captured_at_ns);
        }
    }

    fn silence(&mut self, frames: u32) {
        if !self.active.load(Ordering::SeqCst) {
            return;
        }
        if let Some(p) = lock(&self.slot).as_mut() {
            p.push_silence(frames);
        }
    }

    fn discontinuity(&mut self) {
        if !self.active.load(Ordering::SeqCst) {
            return;
        }
        if let Some(p) = lock(&self.slot).as_mut() {
            p.mark_discontinuity();
        }
    }

    fn error(&mut self, error: AudioError) {
        if self.active.load(Ordering::SeqCst) {
            let _ = self.events.send(Msg::StreamError {
                channel: self.channel,
                generation: self.generation,
                error,
            });
        }
    }
}

struct ActiveStream {
    stream: Box<dyn CaptureStream>,
    active: Arc<AtomicBool>,
    generation: u64,
}

struct Worker {
    backend: Box<dyn CaptureBackend>,
    config: EngineConfig,
    state: State,
    shared: Arc<Shared>,
    events: Sender<Msg>,
    senders: [FrameSender; 2],
    reported_drops: [u64; 2],
    slots: [Slot; 2],
    streams: [Option<ActiveStream>; 2],
    echo: Arc<Mutex<EchoDetector>>,
    timers: Vec<(Instant, TimerId)>,
    on_status: Option<StatusCb>,
    on_levels: Option<LevelsCb>,
    last_status: AudioStatus,
    next_levels: Option<Instant>,
    next_echo: Option<Instant>,
    next_generation: u64,
}

impl Worker {
    fn run(mut self, rx: Receiver<Msg>) {
        let tx = self.events.clone();
        let sink: EventSink = Arc::new(move |e| {
            let _ = tx.send(Msg::Event(e));
        });
        let _ = self.backend.watch(sink);
        loop {
            let now = Instant::now();
            self.tick(now);
            let msg = match self.next_wake() {
                Some(at) => match rx.recv_timeout(at.saturating_duration_since(Instant::now())) {
                    Ok(m) => Some(m),
                    Err(crossbeam_channel::RecvTimeoutError::Timeout) => None,
                    Err(_) => break,
                },
                None => match rx.recv() {
                    Ok(m) => Some(m),
                    Err(_) => break,
                },
            };
            if let Some(m) = msg {
                match m {
                    Msg::Shutdown => break,
                    m => self.handle(m),
                }
            }
        }
        for c in [Channel::System, Channel::Microphone] {
            self.close_stream(c);
        }
    }

    fn handle(&mut self, msg: Msg) {
        match msg {
            Msg::Event(e) => self.dispatch(Input::Event(e)),
            Msg::StreamError {
                channel,
                generation,
                error,
            } => {
                let current = self.streams[idx(channel)]
                    .as_ref()
                    .is_some_and(|s| s.generation == generation);
                if current {
                    self.dispatch(Input::Event(EngineEvent::StreamError { channel, error }));
                }
            }
            Msg::TogglePaused => {
                let paused = match self.state.listening() {
                    ListeningState::Listening => true,
                    ListeningState::Paused => false,
                    ListeningState::Idle => return,
                };
                self.dispatch(Input::Event(EngineEvent::Command(
                    EngineCommand::SetPaused(paused),
                )));
            }
            Msg::ListDevices(reply) => {
                let _ = reply.send(self.backend.list_devices());
            }
            Msg::OnStatus(cb) => self.on_status = Some(cb),
            Msg::OnLevels(cb) => self.on_levels = Some(cb),
            Msg::Shutdown => {}
        }
    }

    fn next_wake(&self) -> Option<Instant> {
        self.timers
            .iter()
            .map(|t| t.0)
            .chain(self.next_levels)
            .chain(self.next_echo)
            .min()
    }

    /// Fires due timers, levels and echo evaluation.
    fn tick(&mut self, now: Instant) {
        while let Some(pos) = self.timers.iter().position(|t| t.0 <= now) {
            let (_, id) = self.timers.swap_remove(pos);
            self.dispatch(Input::Timer(id));
        }
        if self.state.listening() != ListeningState::Listening {
            return;
        }
        if self.next_levels.is_some_and(|t| now >= t) {
            self.next_levels = Some(now + self.config.level_interval);
            self.sync_drops();
            if let Some(cb) = &self.on_levels {
                cb(self.shared.levels());
            }
        }
        if self.next_echo.is_some_and(|t| now >= t) {
            self.next_echo = Some(now + ECHO_INTERVAL);
            let suspected = lock(&self.echo).evaluate().suspected;
            self.shared.echo.store(suspected, Ordering::Relaxed);
            self.publish_status();
        }
    }

    fn sync_drops(&mut self) {
        for i in 0..2 {
            let d = self.senders[i].dropped();
            if d > self.reported_drops[i] {
                self.shared.meters[i].add_drops(d - self.reported_drops[i]);
                self.reported_drops[i] = d;
            }
        }
    }

    fn dispatch(&mut self, input: Input) {
        let mut queue = VecDeque::from([input]);
        while let Some(input) = queue.pop_front() {
            let now = Instant::now();
            for action in step(&mut self.state, input, now) {
                match action {
                    Action::OpenStream { channel, selection } => {
                        queue.push_back(match self.open_stream(channel, &selection) {
                            Ok(device) => Input::Opened { channel, device },
                            Err(error) => Input::OpenFailed { channel, error },
                        });
                    }
                    Action::CloseStream { channel } => self.close_stream(channel),
                    Action::ScheduleTimer { timer, at } => self.timers.push((at, timer)),
                    Action::EmitStatus => {}
                }
            }
        }
        self.after_dispatch(Instant::now());
    }

    fn after_dispatch(&mut self, now: Instant) {
        if self.state.listening() == ListeningState::Listening {
            self.next_levels
                .get_or_insert(now + self.config.level_interval);
            self.next_echo.get_or_insert(now + ECHO_INTERVAL);
        } else {
            if self.next_levels.take().is_some() {
                self.reset_meters();
            }
            self.next_echo = None;
            self.timers.clear();
            lock(&self.echo).reset();
            self.shared.echo.store(false, Ordering::Relaxed);
        }
        self.publish_status();
    }

    /// Zeroes the meters (drops counter kept) and emits one final snapshot so
    /// the UI meters fall to zero when listening stops.
    fn reset_meters(&mut self) {
        self.sync_drops();
        for i in 0..2 {
            // Holding the slot lock orders the reset after any in-flight push.
            let _g = lock(&self.slots[i]);
            self.shared.meters[i].update(&[], false);
        }
        if let Some(cb) = &self.on_levels {
            cb(self.shared.levels());
        }
    }

    fn publish_status(&mut self) {
        let status = status_of(&self.state, self.shared.echo.load(Ordering::Relaxed));
        if status != self.last_status {
            self.last_status = status.clone();
            *lock(&self.shared.status) = status.clone();
            if let Some(cb) = &self.on_status {
                cb(status);
            }
        }
    }

    fn close_stream(&mut self, channel: Channel) {
        if let Some(mut s) = self.streams[idx(channel)].take() {
            s.active.store(false, Ordering::SeqCst);
            let _ = s.stream.stop();
        }
    }

    fn open_stream(
        &mut self,
        channel: Channel,
        selection: &DeviceSelection,
    ) -> Result<DeviceInfo, AudioError> {
        let i = idx(channel);
        self.close_stream(channel);
        let active = Arc::new(AtomicBool::new(false));
        let generation = self.next_generation;
        self.next_generation += 1;
        let sink = Box::new(EngineSink {
            channel,
            active: Arc::clone(&active),
            slot: Arc::clone(&self.slots[i]),
            events: self.events.clone(),
            generation,
        });
        let mut stream = self.backend.open(channel, selection, sink)?;
        let format = stream.format();
        {
            let mut slot = lock(&self.slots[i]);
            match slot.as_mut() {
                // Same format: keep the pipeline (seq keeps counting) and reset it.
                Some(p) if *p.input_format() == format => p.reset(),
                old => {
                    // Carry the sequence over so `seq` never restarts at 0.
                    let seq = old.map_or(0, |p| p.seq());
                    let mut p = ChannelPipeline::new(
                        channel,
                        format,
                        self.config.output,
                        Box::new(EnergyVad::new(self.config.output.frame_ms)),
                        Arc::clone(&self.shared.meters[i]),
                        self.senders[i].clone(),
                    )?;
                    p.set_seq(seq);
                    let echo = Arc::clone(&self.echo);
                    p.set_tap(Box::new(move |f| {
                        let mut e = lock(&echo);
                        match channel {
                            Channel::System => e.push_system(&f.samples),
                            Channel::Microphone => e.push_microphone(&f.samples),
                        }
                    }));
                    *slot = Some(p);
                }
            }
        }
        active.store(true, Ordering::SeqCst);
        if let Err(e) = stream.start() {
            active.store(false, Ordering::SeqCst);
            let _ = stream.stop();
            return Err(e);
        }
        let device = stream.device().clone();
        self.streams[i] = Some(ActiveStream {
            stream,
            active,
            generation,
        });
        Ok(device)
    }
}

#[cfg(all(test, feature = "testing"))]
mod tests {
    use super::*;
    use crate::testing::{FakeBackend, FakeHandle, Waveform};
    use crate::{DeviceEvent, DeviceKind};
    use std::sync::atomic::AtomicUsize;

    const T: Duration = Duration::from_secs(3);

    fn engine() -> (AudioEngine, FakeHandle) {
        let b = FakeBackend::with_default_devices();
        let h = b.handle();
        (AudioEngine::new(Box::new(b), EngineConfig::default()), h)
    }

    fn wait_until(f: impl Fn() -> bool) -> bool {
        let end = Instant::now() + T;
        while Instant::now() < end {
            if f() {
                return true;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        f()
    }

    fn next_frame(rx: &FrameReceiver) -> crate::AudioFrame {
        rx.recv_timeout(T).expect("frame expected")
    }

    #[test]
    fn nothing_is_opened_before_start_listening() {
        let (e, h) = engine();
        std::thread::sleep(Duration::from_millis(150));
        assert_eq!(h.open_attempts(Channel::System), 0);
        assert_eq!(h.open_attempts(Channel::Microphone), 0);
        assert_eq!(e.status().listening, ListeningState::Idle);
        let rx = e.subscribe(Channel::System).unwrap();
        assert!(rx.is_empty());
        assert!(e.subscribe(Channel::System).is_none());
    }

    #[test]
    fn start_delivers_24k_480_sample_frames() {
        let (e, h) = engine();
        let sys = e.subscribe(Channel::System).unwrap();
        let mic = e.subscribe(Channel::Microphone).unwrap();
        e.start_listening();
        for rx in [&sys, &mic] {
            let f = next_frame(rx);
            assert_eq!(f.sample_rate, 24_000);
            assert_eq!(f.samples.len(), 480);
            assert!(f.discontinuity);
        }
        assert!(wait_until(
            || e.status().system.state == crate::supervisor::ChannelState::Capturing
        ));
        assert_eq!(e.status().listening, ListeningState::Listening);
        assert_eq!(h.opens(Channel::System), 1);
        assert_eq!(
            e.status().system.device.map(|d| d.id),
            Some("speakers".to_string())
        );
    }

    #[test]
    fn pause_stops_frames_and_resume_flags_discontinuity() {
        let (e, h) = engine();
        let rx = e.subscribe(Channel::System).unwrap();
        e.start_listening();
        next_frame(&rx);
        e.set_paused(true);
        assert!(wait_until(|| e.status().listening == ListeningState::Paused));
        // Frames pushed before the pause was processed may still be queued.
        rx.drain().for_each(drop);
        let paused_at = h.now_ns();
        assert_eq!(h.open_streams(Channel::System), 0);
        assert_eq!(h.open_streams(Channel::Microphone), 0);
        std::thread::sleep(Duration::from_millis(150));
        let late: Vec<_> = rx.drain().collect();
        assert!(late.iter().all(|f| f.captured_at_ns <= paused_at));
        assert!(late.is_empty());
        e.set_paused(false);
        let f = next_frame(&rx);
        assert!(f.discontinuity);
        assert_eq!(h.opens(Channel::System), 2);
    }

    #[test]
    fn toggle_paused_and_stop() {
        let (e, h) = engine();
        e.toggle_paused(); // Idle: ignored
        e.start_listening();
        e.toggle_paused();
        assert!(wait_until(|| e.status().listening == ListeningState::Paused));
        e.toggle_paused();
        assert!(wait_until(
            || e.status().listening == ListeningState::Listening
        ));
        e.set_paused(true);
        e.stop_listening();
        assert!(wait_until(|| e.status().listening == ListeningState::Idle));
        assert_eq!(h.open_streams(Channel::System), 0);
    }

    #[test]
    fn stream_error_reconnects_and_frames_resume() {
        let (e, h) = engine();
        let rx = e.subscribe(Channel::Microphone).unwrap();
        e.start_listening();
        next_frame(&rx);
        h.inject_stream_error(Channel::Microphone, AudioError::Backend("boom".into()));
        assert!(wait_until(|| h.opens(Channel::Microphone) == 2));
        // A frame flagged discontinuity arrives after the reconnect.
        let end = Instant::now() + T;
        let mut seen = false;
        while Instant::now() < end && !seen {
            if let Ok(f) = rx.recv_timeout(Duration::from_millis(100)) {
                seen = f.discontinuity;
            }
        }
        assert!(seen);
        assert!(wait_until(
            || e.status().microphone.state == crate::supervisor::ChannelState::Capturing
        ));
    }

    #[test]
    fn open_failures_are_retried_with_backoff() {
        let (e, h) = engine();
        // Shared counter: system and microphone each fail twice.
        h.fail_next_opens(4);
        let rx = e.subscribe(Channel::System).unwrap();
        e.start_listening();
        // 200 ms + 500 ms of backoff, then it works.
        let f = rx
            .recv_timeout(Duration::from_secs(4))
            .expect("frame after retries");
        assert_eq!(f.samples.len(), 480);
        assert!(h.open_attempts(Channel::System) >= 3);
    }

    #[test]
    fn specific_device_removed_falls_back_and_frames_continue() {
        let b = FakeBackend::new(vec![
            crate::testing::device("speakers", DeviceKind::Render, true),
            crate::testing::device("mic", DeviceKind::Capture, true),
            crate::testing::device("usb", DeviceKind::Capture, false),
        ]);
        let h = b.handle();
        let e = AudioEngine::new(Box::new(b), EngineConfig::default());
        let rx = e.subscribe(Channel::Microphone).unwrap();
        e.select_device(Channel::Microphone, DeviceSelection::Specific("usb".into()));
        e.start_listening();
        assert!(wait_until(
            || e.status().microphone.device.map(|d| d.id) == Some("usb".into())
        ));
        h.remove_device("usb");
        assert!(wait_until(|| e.status().microphone.fallback));
        assert!(wait_until(
            || e.status().microphone.device.map(|d| d.id) == Some("mic".into())
        ));
        rx.drain().for_each(drop);
        next_frame(&rx);
        h.add_device(crate::testing::device("usb", DeviceKind::Capture, false));
        assert!(wait_until(|| !e.status().microphone.fallback
            && e.status().microphone.device.map(|d| d.id)
                == Some("usb".into())));
    }

    #[test]
    fn default_change_reopens_default_channels_after_debounce() {
        let (e, h) = engine();
        h.add_device(crate::testing::device("spk2", DeviceKind::Render, false));
        e.start_listening();
        assert!(wait_until(|| h.opens(Channel::System) == 1));
        h.set_default("spk2");
        h.set_default("spk2");
        assert!(wait_until(
            || e.status().system.device.map(|d| d.id) == Some("spk2".into())
        ));
        assert_eq!(h.opens(Channel::System), 2);
        assert_eq!(h.opens(Channel::Microphone), 1);
    }

    #[test]
    fn disabled_channel_stays_closed() {
        let (e, h) = engine();
        e.set_channel_enabled(Channel::Microphone, false);
        e.start_listening();
        assert!(wait_until(|| h.opens(Channel::System) == 1));
        std::thread::sleep(Duration::from_millis(100));
        assert_eq!(h.open_attempts(Channel::Microphone), 0);
    }

    #[test]
    fn levels_fire_only_while_listening() {
        let (e, _h) = engine();
        let n = Arc::new(AtomicUsize::new(0));
        let n2 = Arc::clone(&n);
        e.on_levels(Box::new(move |_| {
            n2.fetch_add(1, Ordering::SeqCst);
        }));
        std::thread::sleep(Duration::from_millis(250));
        assert_eq!(n.load(Ordering::SeqCst), 0);
        e.start_listening();
        assert!(wait_until(|| n.load(Ordering::SeqCst) >= 3));
        e.stop_listening();
        assert!(wait_until(|| e.status().listening == ListeningState::Idle));
        std::thread::sleep(Duration::from_millis(100));
        let after = n.load(Ordering::SeqCst);
        std::thread::sleep(Duration::from_millis(250));
        assert_eq!(n.load(Ordering::SeqCst), after);
    }

    #[test]
    fn stale_stream_error_is_ignored_after_reopen() {
        let (e, h) = engine();
        e.start_listening();
        assert!(wait_until(|| h.opens(Channel::Microphone) == 1));
        e.set_paused(true);
        assert!(wait_until(|| e.status().listening == ListeningState::Paused));
        e.set_paused(false);
        assert!(wait_until(|| h.opens(Channel::Microphone) == 2));
        assert!(wait_until(
            || e.status().microphone.state == crate::supervisor::ChannelState::Capturing
        ));
        // Generation 1 is the first stream, long replaced.
        let _ = e.tx.send(Msg::StreamError {
            channel: Channel::Microphone,
            generation: 1,
            error: AudioError::Backend("stale".into()),
        });
        std::thread::sleep(Duration::from_millis(500));
        assert_eq!(h.opens(Channel::Microphone), 2);
        assert_eq!(h.open_streams(Channel::Microphone), 1);
        assert_eq!(
            e.status().microphone.state,
            crate::supervisor::ChannelState::Capturing
        );
    }

    #[test]
    fn seq_continues_across_format_change() {
        let (e, h) = engine();
        let rx = e.subscribe(Channel::System).unwrap();
        e.start_listening();
        let mut last = next_frame(&rx).seq;
        std::thread::sleep(Duration::from_millis(150));
        e.set_paused(true);
        assert!(wait_until(|| e.status().listening == ListeningState::Paused));
        if let Some(f) = rx.drain().last() {
            last = f.seq;
        }
        assert!(last > 0);
        h.set_format(
            Channel::System,
            crate::convert::InputFormat {
                sample_rate: 24_000,
                channels: 1,
                kind: crate::convert::SampleKind::I16,
            },
        );
        e.set_paused(false);
        let f = next_frame(&rx);
        assert_eq!(f.seq, last + 1);
        assert!(f.discontinuity);
    }

    #[test]
    fn levels_snapshot_is_zeroed_on_pause() {
        let (e, _h) = engine();
        let seen = Arc::new(Mutex::new(Vec::new()));
        let s2 = Arc::clone(&seen);
        e.on_levels(Box::new(move |l| lock(&s2).push(l)));
        e.start_listening();
        assert!(wait_until(|| lock(&seen)
            .iter()
            .any(|l| l.system.rms_db > -90.0)));
        e.set_paused(true);
        assert!(wait_until(|| e.status().listening == ListeningState::Paused));
        let last = *lock(&seen).last().unwrap();
        assert_eq!(last.system.rms_db, -100.0);
        assert_eq!(last.system.peak, 0.0);
        assert!(!last.system.speech && !last.microphone.speech);
        assert_eq!(e.levels().system, last.system);
        // No further callbacks while paused.
        let n = lock(&seen).len();
        std::thread::sleep(Duration::from_millis(200));
        assert_eq!(lock(&seen).len(), n);
    }

    #[test]
    fn status_callback_fires_on_change_only_and_serializes() {
        let (e, _h) = engine();
        let seen = Arc::new(Mutex::new(Vec::new()));
        let s2 = Arc::clone(&seen);
        e.on_status(Box::new(move |s| lock(&s2).push(s)));
        e.start_listening();
        assert!(wait_until(|| e.status().system.state
            == crate::supervisor::ChannelState::Capturing
            && e.status().microphone.state
                == crate::supervisor::ChannelState::Capturing));
        std::thread::sleep(Duration::from_millis(100));
        let v = lock(&seen).clone();
        assert!(!v.is_empty());
        assert!(v.windows(2).all(|w| w[0] != w[1]));
        let json = serde_json::to_value(e.status()).unwrap();
        assert_eq!(json["listening"], "listening");
        assert_eq!(json["echoSuspected"], false);
        assert_eq!(json["system"]["state"]["kind"], "capturing");
        assert_eq!(json["system"]["device"]["isDefault"], true);
        let l = serde_json::to_value(e.levels()).unwrap();
        assert!(l["system"]["rmsDb"].is_number());
    }

    #[test]
    fn list_devices_goes_through_backend() {
        let (e, _h) = engine();
        assert_eq!(e.list_devices().unwrap().len(), 2);
    }

    #[test]
    fn silence_waveform_uses_silence_path() {
        let b =
            FakeBackend::with_default_devices().with_waveform(Channel::System, Waveform::Silence);
        let e = AudioEngine::new(Box::new(b), EngineConfig::default());
        let rx = e.subscribe(Channel::System).unwrap();
        e.start_listening();
        let f = next_frame(&rx);
        assert!(f.samples.iter().all(|&s| s == 0));
    }

    #[test]
    fn shutdown_joins_promptly_and_closes_streams() {
        let (mut e, h) = engine();
        e.start_listening();
        assert!(wait_until(|| h.opens(Channel::System) == 1));
        let t = Instant::now();
        e.shutdown();
        e.shutdown();
        assert!(t.elapsed() < Duration::from_secs(2));
        assert_eq!(h.open_streams(Channel::System), 0);
        assert!(e.list_devices().is_err());
    }

    #[test]
    fn drop_joins() {
        let (e, h) = engine();
        e.start_listening();
        assert!(wait_until(|| h.opens(Channel::System) == 1));
        drop(e);
        assert_eq!(h.open_streams(Channel::System), 0);
    }

    #[test]
    fn device_events_reach_the_supervisor() {
        let (e, h) = engine();
        e.start_listening();
        assert!(wait_until(|| h.opens(Channel::System) == 1));
        h.emit(DeviceEvent::StateChanged {
            id: "other".into(),
            active: false,
        });
        std::thread::sleep(Duration::from_millis(50));
        assert_eq!(h.opens(Channel::System), 1);
    }
}
