//! PulseAudio-API implementation of `CaptureBackend` for Linux (ADR-022).
//!
//! The same client API is served by PipeWire (`pipewire-pulse`), so one backend
//! covers both servers. System audio is recorded from the monitor source of a
//! sink; the microphone from a regular source.
//!
//! Every stream owns a dedicated thread with its own main loop and connection:
//! libpulse objects are not `Send`, so they live and die on that thread. No
//! audio is written to disk.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, OnceLock};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use copilot_audio_core::backend::{
    CaptureBackend, CaptureSink, CaptureStream, DeviceEvent, DeviceInfo, DeviceKind,
    DeviceSelection, EngineEvent, EventSink,
};
use copilot_audio_core::convert::{InputFormat, SampleKind};
use copilot_audio_core::{AudioError, Channel};
use libpulse_binding::callbacks::ListResult;
use libpulse_binding::context::subscribe::{Facility, InterestMaskSet, Operation};
use libpulse_binding::context::{Context, FlagSet as ContextFlags, State as ContextState};
use libpulse_binding::def::BufferAttr;
use libpulse_binding::error::PAErr;
use libpulse_binding::mainloop::standard::Mainloop;
use libpulse_binding::sample::{Format, Spec};
use libpulse_binding::stream::{FlagSet as StreamFlags, PeekResult, State as StreamState, Stream};
use libpulse_binding::time::MicroSeconds;

const CLIENT_NAME: &str = "AI Meeting Copilot";
/// Upper bound for connecting, querying or opening a stream.
const REPLY_TIMEOUT: Duration = Duration::from_secs(4);
/// Upper bound for `open()`; larger than any single step it waits for.
const OPEN_TIMEOUT: Duration = Duration::from_secs(5);
/// Main-loop wait while capturing; bounds how long `stop()` takes.
const CAPTURE_WAIT: Duration = Duration::from_millis(20);
/// Main-loop wait of the device watcher, which is idle most of the time.
const WATCH_WAIT: Duration = Duration::from_millis(250);
/// Pause between connection attempts of the device watcher.
const WATCH_RETRY: Duration = Duration::from_secs(1);
/// Requested length of each captured fragment.
const FRAGMENT_MS: u32 = 20;
/// System audio may legitimately stop while nothing plays; after this long the
/// timeline is filled with silence. Well above normal scheduling jitter.
const SYSTEM_GAP: Duration = Duration::from_millis(250);
/// While no audio arrives, how often to check that the device still exists:
/// PipeWire keeps the stream open, silent, when its device disappears.
const PRESENCE_CHECK: Duration = Duration::from_secs(1);
/// A microphone that delivers nothing for this long is considered failed.
const MIC_DEAD_AFTER: Duration = Duration::from_secs(5);

fn pa_error(e: PAErr) -> AudioError {
    AudioError::Backend(
        e.to_string()
            .unwrap_or_else(|| format!("pulse error {}", e.0)),
    )
}

fn server_lost() -> AudioError {
    AudioError::DeviceUnavailable("audio server connection lost".into())
}

/// Monotonic clock shared by both channels, in nanoseconds.
fn now_ns() -> u64 {
    static EPOCH: OnceLock<Instant> = OnceLock::new();
    EPOCH.get_or_init(Instant::now).elapsed().as_nanos() as u64
}

/// A device the user can pick, plus what is needed to record from it.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Endpoint {
    info: DeviceInfo,
    /// Server index: a device that vanishes and returns gets a new one.
    index: u32,
    /// Source to record from: the sink's monitor, or the source itself.
    record_from: String,
    rate: u32,
    channels: u8,
}

/// Devices known to the server at one point in time.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct Snapshot(Vec<Endpoint>);

impl Snapshot {
    fn devices(&self) -> Vec<DeviceInfo> {
        self.0.iter().map(|e| e.info.clone()).collect()
    }

    fn default_id(&self, kind: DeviceKind) -> Option<&str> {
        self.0
            .iter()
            .find(|e| e.info.kind == kind && e.info.is_default)
            .map(|e| e.info.id.as_str())
    }

    /// Whether the very same device (not a re-created one) is still there.
    fn contains(&self, other: &Endpoint) -> bool {
        self.0.iter().any(|e| {
            e.info.id == other.info.id && e.info.kind == other.info.kind && e.index == other.index
        })
    }

    fn resolve(
        &self,
        kind: DeviceKind,
        selection: &DeviceSelection,
    ) -> Result<&Endpoint, AudioError> {
        let mut candidates = self.0.iter().filter(|e| e.info.kind == kind);
        match selection {
            DeviceSelection::Default => candidates
                .find(|e| e.info.is_default)
                .ok_or_else(|| AudioError::DeviceNotFound("default device".into())),
            DeviceSelection::Specific(id) => candidates
                .find(|e| &e.info.id == id)
                .ok_or_else(|| AudioError::DeviceNotFound(id.clone())),
        }
    }
}

/// Events that turn `old` into `new`.
fn diff(old: &Snapshot, new: &Snapshot) -> Vec<DeviceEvent> {
    let mut events: Vec<DeviceEvent> = old
        .0
        .iter()
        .filter(|e| !new.contains(e))
        .map(|e| DeviceEvent::Removed {
            id: e.info.id.clone(),
        })
        .collect();
    events.extend(
        new.0
            .iter()
            .filter(|e| !old.contains(e))
            .map(|e| DeviceEvent::Added(e.info.clone())),
    );
    events.extend(
        [DeviceKind::Render, DeviceKind::Capture]
            .into_iter()
            .filter(|kind| old.default_id(*kind) != new.default_id(*kind))
            .map(|kind| DeviceEvent::DefaultChanged { kind }),
    );
    events
}

/// Stream format to request: float samples, at most 48 kHz stereo. The server
/// converts, which avoids handling exotic layouts here.
fn capture_spec(endpoint: &Endpoint) -> Result<Spec, AudioError> {
    let spec = Spec {
        format: Format::F32le,
        channels: endpoint.channels.clamp(1, 2),
        rate: endpoint.rate.clamp(8_000, 48_000),
    };
    if spec.is_valid() {
        Ok(spec)
    } else {
        Err(AudioError::UnsupportedFormat(format!("{spec:?}")))
    }
}

/// Partial replies of the three queries that make up a [`Snapshot`].
#[derive(Default)]
struct Replies {
    failed: bool,
    defaults: Option<(Option<String>, Option<String>)>,
    sinks: Option<Vec<Endpoint>>,
    sources: Option<Vec<Endpoint>>,
}

/// A connected client. Field order matters: the context goes first on drop.
struct Connection {
    context: Context,
    mainloop: Mainloop,
}

impl Connection {
    fn open() -> Result<Self, AudioError> {
        let mainloop =
            Mainloop::new().ok_or_else(|| AudioError::Backend("cannot create main loop".into()))?;
        let mut context = Context::new(&mainloop, CLIENT_NAME)
            .ok_or_else(|| AudioError::Backend("cannot create audio context".into()))?;
        context
            .connect(None, ContextFlags::NOAUTOSPAWN, None)
            .map_err(pa_error)?;
        let mut connection = Self { context, mainloop };
        connection.wait_until(|c| Ok(c.context.get_state() == ContextState::Ready))?;
        Ok(connection)
    }

    /// Runs one main-loop iteration, waiting at most `timeout` for activity.
    fn pump(&mut self, timeout: Duration) -> Result<(), AudioError> {
        let timeout = MicroSeconds(timeout.as_micros() as u64);
        self.mainloop.prepare(Some(timeout)).map_err(pa_error)?;
        self.mainloop.poll().map_err(pa_error)?;
        self.mainloop.dispatch().map_err(pa_error)?;
        match self.context.get_state() {
            ContextState::Failed | ContextState::Terminated => Err(server_lost()),
            _ => Ok(()),
        }
    }

    fn wait_until(
        &mut self,
        mut done: impl FnMut(&Self) -> Result<bool, AudioError>,
    ) -> Result<(), AudioError> {
        let deadline = Instant::now() + REPLY_TIMEOUT;
        while !done(self)? {
            if Instant::now() >= deadline {
                return Err(AudioError::Backend("audio server did not reply".into()));
            }
            self.pump(CAPTURE_WAIT)?;
        }
        Ok(())
    }

    fn snapshot(&mut self) -> Result<Snapshot, AudioError> {
        let replies = Rc::new(RefCell::new(Replies::default()));
        let introspect = self.context.introspect();

        let r = Rc::clone(&replies);
        let _server = introspect.get_server_info(move |info| {
            let name = |n: &Option<std::borrow::Cow<'_, str>>| n.as_ref().map(|n| n.to_string());
            r.borrow_mut().defaults = Some((
                name(&info.default_sink_name),
                name(&info.default_source_name),
            ));
        });

        let r = Rc::clone(&replies);
        let mut found = Vec::new();
        let _sinks = introspect.get_sink_info_list(move |item| match item {
            ListResult::Item(sink) => {
                // A sink without a monitor cannot be recorded.
                if let (Some(id), Some(monitor)) = (&sink.name, &sink.monitor_source_name) {
                    found.push(Endpoint {
                        info: device_info(id, sink.description.as_deref(), DeviceKind::Render),
                        index: sink.index,
                        record_from: monitor.to_string(),
                        rate: sink.sample_spec.rate,
                        channels: sink.sample_spec.channels,
                    });
                }
            }
            ListResult::End => r.borrow_mut().sinks = Some(std::mem::take(&mut found)),
            ListResult::Error => r.borrow_mut().failed = true,
        });

        let r = Rc::clone(&replies);
        let mut found = Vec::new();
        let _sources = introspect.get_source_info_list(move |item| match item {
            ListResult::Item(source) => {
                // Monitors carry system audio; they are not microphones.
                if let (Some(id), None) = (&source.name, source.monitor_of_sink) {
                    found.push(Endpoint {
                        info: device_info(id, source.description.as_deref(), DeviceKind::Capture),
                        index: source.index,
                        record_from: id.to_string(),
                        rate: source.sample_spec.rate,
                        channels: source.sample_spec.channels,
                    });
                }
            }
            ListResult::End => r.borrow_mut().sources = Some(std::mem::take(&mut found)),
            ListResult::Error => r.borrow_mut().failed = true,
        });

        let pending = Rc::clone(&replies);
        self.wait_until(move |_| {
            let r = pending.borrow();
            // Not an empty list: that would look like every device vanished.
            if r.failed {
                return Err(AudioError::Backend("cannot list audio devices".into()));
            }
            Ok(r.defaults.is_some() && r.sinks.is_some() && r.sources.is_some())
        })?;

        let mut r = replies.borrow_mut();
        let (sink, source) = r.defaults.take().unwrap_or_default();
        let mut endpoints = r.sinks.take().unwrap_or_default();
        endpoints.extend(r.sources.take().unwrap_or_default());
        for e in &mut endpoints {
            let default = match e.info.kind {
                DeviceKind::Render => &sink,
                DeviceKind::Capture => &source,
            };
            e.info.is_default = default.as_deref() == Some(e.info.id.as_str());
        }
        Ok(Snapshot(endpoints))
    }
}

fn device_info(id: &str, description: Option<&str>, kind: DeviceKind) -> DeviceInfo {
    DeviceInfo {
        id: id.to_string(),
        name: description.unwrap_or(id).to_string(),
        kind,
        is_default: false,
    }
}

/// Capture backend over the PulseAudio client API.
#[derive(Debug, Default)]
pub struct PulseBackend {
    watcher: Option<Watcher>,
}

impl CaptureBackend for PulseBackend {
    fn list_devices(&self) -> Result<Vec<DeviceInfo>, AudioError> {
        Ok(Connection::open()?.snapshot()?.devices())
    }

    fn open(
        &mut self,
        channel: Channel,
        selection: &DeviceSelection,
        sink: Box<dyn CaptureSink>,
    ) -> Result<Box<dyn CaptureStream>, AudioError> {
        let selection = selection.clone();
        let stop = Arc::new(AtomicBool::new(false));
        let (ready_tx, ready_rx) = mpsc::channel::<Result<(DeviceInfo, InputFormat), AudioError>>();
        let (start_tx, start_rx) = mpsc::channel::<Sender<()>>();

        let thread_stop = Arc::clone(&stop);
        let handle = thread::Builder::new()
            .name(format!("pulse-{channel:?}"))
            .spawn(move || {
                let mut sink = sink;
                let mut recording = match Recording::open(channel, &selection) {
                    Ok(r) => r,
                    Err(e) => {
                        let _ = ready_tx.send(Err(e));
                        return Ok(());
                    }
                };
                let _ = ready_tx.send(Ok((recording.endpoint.info.clone(), recording.format)));
                // Wait for start(); a closed channel means stop()/drop before start.
                let Ok(started) = start_rx.recv() else {
                    return Ok(());
                };
                let _ = started.send(());
                recording
                    .run(channel, sink.as_mut(), &thread_stop)
                    .inspect_err(|e| sink.error(e.clone()))
            })
            .map_err(|e| AudioError::Backend(format!("cannot spawn capture thread: {e}")))?;

        let (info, format) = match ready_rx.recv_timeout(OPEN_TIMEOUT) {
            Ok(Ok(v)) => v,
            Ok(Err(e)) => {
                let _ = handle.join();
                return Err(e);
            }
            // The thread is detached; dropping `start_tx` makes it quit.
            Err(mpsc::RecvTimeoutError::Timeout) => {
                return Err(AudioError::Backend("open timed out".into()));
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                let _ = handle.join();
                return Err(AudioError::Backend(
                    "capture thread ended during open".into(),
                ));
            }
        };
        Ok(Box::new(PulseStream {
            info,
            format,
            stop,
            start_tx: Some(start_tx),
            thread: Some(handle),
        }))
    }

    /// Never fails if the server is down: the watcher keeps trying to connect.
    fn watch(&mut self, events: EventSink) -> Result<(), AudioError> {
        // Drop any previous watcher first so events are never delivered twice.
        self.watcher = None;
        self.watcher = Some(Watcher::start(events)?);
        Ok(())
    }
}

/// Stream owned by the capture thread. The stream goes before its connection
/// on drop.
struct Recording {
    stream: Stream,
    connection: Connection,
    endpoint: Endpoint,
    format: InputFormat,
}

impl Recording {
    /// Opens a paused ("corked") stream on the selected device.
    fn open(channel: Channel, selection: &DeviceSelection) -> Result<Self, AudioError> {
        let kind = match channel {
            Channel::System => DeviceKind::Render,
            Channel::Microphone => DeviceKind::Capture,
        };
        let mut connection = Connection::open()?;
        let snapshot = connection.snapshot()?;
        let endpoint = snapshot.resolve(kind, selection)?;
        let spec = capture_spec(endpoint)?;
        let format = InputFormat {
            sample_rate: spec.rate,
            channels: u16::from(spec.channels),
            kind: SampleKind::F32,
        };

        let mut stream = Stream::new(&mut connection.context, "Transcripción", &spec, None)
            .ok_or_else(|| pa_error(connection.context.errno()))?;
        let attr = BufferAttr {
            maxlength: u32::MAX,
            tlength: u32::MAX,
            prebuf: u32::MAX,
            minreq: u32::MAX,
            fragsize: spec.rate * FRAGMENT_MS / 1000 * format.bytes_per_frame() as u32,
        };
        // DONT_MOVE: device changes are the supervisor's job (ADR-015), so the
        // stream must fail instead of silently moving to another device.
        let flags =
            StreamFlags::START_CORKED | StreamFlags::DONT_MOVE | StreamFlags::ADJUST_LATENCY;
        stream
            .connect_record(Some(&endpoint.record_from), Some(&attr), flags)
            .map_err(pa_error)?;
        connection.wait_until(|c| match stream.get_state() {
            StreamState::Ready => Ok(true),
            StreamState::Failed | StreamState::Terminated => Err(pa_error(c.context.errno())),
            _ => Ok(false),
        })?;

        Ok(Self {
            stream,
            endpoint: endpoint.clone(),
            connection,
            format,
        })
    }

    fn device_gone(&self) -> AudioError {
        AudioError::DeviceUnavailable(self.endpoint.info.name.clone())
    }

    /// Delivers audio until `stop` is set. Returns the error that ended the stream.
    fn run(
        &mut self,
        channel: Channel,
        sink: &mut dyn CaptureSink,
        stop: &AtomicBool,
    ) -> Result<(), AudioError> {
        let rate = u64::from(self.format.sample_rate);
        self.stream.uncork(None);
        let mut last_data = Instant::now();
        // End of the timeline already delivered (data or silence).
        let mut last_emit = last_data;
        let mut last_seen = last_data;

        while !stop.load(Ordering::Acquire) {
            self.connection.pump(CAPTURE_WAIT)?;
            if self.stream.get_state() != StreamState::Ready {
                return Err(self.device_gone());
            }
            if self.drain(sink)? {
                last_data = Instant::now();
                last_emit = last_data;
                last_seen = last_data;
                continue;
            }
            if last_seen.elapsed() > PRESENCE_CHECK {
                if !self.connection.snapshot()?.contains(&self.endpoint) {
                    return Err(self.device_gone());
                }
                last_seen = Instant::now();
            }
            match channel {
                Channel::System if last_data.elapsed() > SYSTEM_GAP => {
                    let frames = last_emit.elapsed().as_nanos() as u64 * rate / 1_000_000_000;
                    if frames > 0 {
                        sink.silence(frames.min(u64::from(u32::MAX)) as u32);
                        // Advance by exactly the emitted duration to avoid drift.
                        last_emit += Duration::from_nanos(frames * 1_000_000_000 / rate);
                    }
                }
                Channel::Microphone if last_data.elapsed() > MIC_DEAD_AFTER => {
                    return Err(AudioError::Backend("microphone delivers no audio".into()));
                }
                _ => {}
            }
        }
        Ok(())
    }

    /// Forwards every fragment available. Returns whether there was any.
    fn drain(&mut self, sink: &mut dyn CaptureSink) -> Result<bool, AudioError> {
        let mut delivered = false;
        loop {
            match self.stream.peek().map_err(pa_error)? {
                PeekResult::Empty => return Ok(delivered),
                PeekResult::Hole(bytes) => {
                    sink.silence((bytes / self.format.bytes_per_frame()) as u32);
                }
                PeekResult::Data(bytes) => sink.data(bytes, now_ns()),
            }
            self.stream.discard().map_err(pa_error)?;
            delivered = true;
        }
    }
}

struct PulseStream {
    info: DeviceInfo,
    format: InputFormat,
    stop: Arc<AtomicBool>,
    start_tx: Option<Sender<Sender<()>>>,
    thread: Option<JoinHandle<Result<(), AudioError>>>,
}

impl CaptureStream for PulseStream {
    fn start(&mut self) -> Result<(), AudioError> {
        let ended = || AudioError::InvalidState("capture thread has ended".into());
        let tx = self
            .start_tx
            .take()
            .ok_or_else(|| AudioError::InvalidState("stream already started or stopped".into()))?;
        let (reply_tx, reply_rx): (_, Receiver<()>) = mpsc::channel();
        tx.send(reply_tx).map_err(|_| ended())?;
        reply_rx.recv().map_err(|_| ended())
    }

    fn stop(&mut self) -> Result<(), AudioError> {
        self.stop.store(true, Ordering::Release);
        // Dropping the sender unblocks a thread that was never started.
        self.start_tx = None;
        match self.thread.take() {
            Some(handle) => handle
                .join()
                .unwrap_or_else(|_| Err(AudioError::Backend("capture thread panicked".into()))),
            None => Ok(()),
        }
    }

    fn device(&self) -> &DeviceInfo {
        &self.info
    }

    fn format(&self) -> InputFormat {
        self.format
    }
}

impl Drop for PulseStream {
    fn drop(&mut self) {
        let _ = self.stop();
    }
}

/// Reports device changes by comparing snapshots whenever the server announces
/// one. Survives server restarts.
#[derive(Debug)]
struct Watcher {
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Watcher {
    fn start(events: EventSink) -> Result<Self, AudioError> {
        let stop = Arc::new(AtomicBool::new(false));
        let thread_stop = Arc::clone(&stop);
        let thread = thread::Builder::new()
            .name("pulse-watch".into())
            .spawn(move || {
                let mut known = None;
                while !thread_stop.load(Ordering::Acquire) {
                    // Any error means the server went away: reconnect.
                    let _ = watch_devices(&mut known, &events, &thread_stop);
                    // Announce every device again once the server is back: a
                    // chosen device may have been replaced by the default one.
                    known = known.map(|_| Snapshot::default());
                    let retry_at = Instant::now() + WATCH_RETRY;
                    while Instant::now() < retry_at && !thread_stop.load(Ordering::Acquire) {
                        thread::sleep(Duration::from_millis(50));
                    }
                }
            })
            .map_err(|e| AudioError::Backend(format!("cannot spawn watcher thread: {e}")))?;
        Ok(Self {
            stop,
            thread: Some(thread),
        })
    }
}

impl Drop for Watcher {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

fn watch_devices(
    known: &mut Option<Snapshot>,
    events: &EventSink,
    stop: &AtomicBool,
) -> Result<(), AudioError> {
    let mut connection = Connection::open()?;
    let dirty = Rc::new(Cell::new(true));
    let flag = Rc::clone(&dirty);
    connection.context.set_subscribe_callback(Some(Box::new(
        move |facility, operation, _index| {
            // `Changed` on a sink/source is mostly volume; default-device
            // changes arrive as a change of the server itself.
            if facility == Some(Facility::Server) || operation != Some(Operation::Changed) {
                flag.set(true);
            }
        },
    )));
    let _subscription = connection.context.subscribe(
        InterestMaskSet::SINK | InterestMaskSet::SOURCE | InterestMaskSet::SERVER,
        |_| {},
    );

    while !stop.load(Ordering::Acquire) {
        if dirty.replace(false) {
            let current = connection.snapshot()?;
            if let Some(previous) = known.as_ref() {
                for event in diff(previous, &current) {
                    events(EngineEvent::Device(event));
                }
            }
            *known = Some(current);
        }
        connection.pump(WATCH_WAIT)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn endpoint(id: &str, kind: DeviceKind, is_default: bool) -> Endpoint {
        Endpoint {
            info: DeviceInfo {
                is_default,
                ..device_info(id, None, kind)
            },
            index: 1,
            record_from: format!("{id}.monitor"),
            rate: 48_000,
            channels: 2,
        }
    }

    fn snapshot() -> Snapshot {
        Snapshot(vec![
            endpoint("speakers", DeviceKind::Render, true),
            endpoint("hdmi", DeviceKind::Render, false),
            endpoint("mic", DeviceKind::Capture, true),
        ])
    }

    #[test]
    fn resolves_default_and_specific_devices_by_kind() {
        let s = snapshot();
        let id = |kind, sel: DeviceSelection| s.resolve(kind, &sel).map(|e| e.info.id.clone());
        assert_eq!(
            id(DeviceKind::Render, DeviceSelection::Default),
            Ok("speakers".into())
        );
        assert_eq!(
            id(DeviceKind::Render, DeviceSelection::Specific("hdmi".into())),
            Ok("hdmi".into())
        );
        // A microphone id is not valid for the system channel.
        assert_eq!(
            id(DeviceKind::Render, DeviceSelection::Specific("mic".into())),
            Err(AudioError::DeviceNotFound("mic".into()))
        );
    }

    #[test]
    fn missing_default_is_reported() {
        assert!(matches!(
            Snapshot::default().resolve(DeviceKind::Capture, &DeviceSelection::Default),
            Err(AudioError::DeviceNotFound(_))
        ));
    }

    #[test]
    fn diff_of_equal_snapshots_is_empty() {
        assert!(diff(&snapshot(), &snapshot()).is_empty());
    }

    #[test]
    fn diff_reports_removed_added_and_default_changes() {
        let new = Snapshot(vec![
            endpoint("hdmi", DeviceKind::Render, false),
            endpoint("bluetooth", DeviceKind::Render, true),
            endpoint("mic", DeviceKind::Capture, true),
        ]);
        assert_eq!(
            diff(&snapshot(), &new),
            vec![
                DeviceEvent::Removed {
                    id: "speakers".into()
                },
                DeviceEvent::Added(endpoint("bluetooth", DeviceKind::Render, true).info),
                DeviceEvent::DefaultChanged {
                    kind: DeviceKind::Render
                },
            ]
        );
    }

    #[test]
    fn a_recreated_device_counts_as_removed_and_added() {
        let mut new = snapshot();
        new.0[0].index = 7;
        assert_eq!(
            diff(&snapshot(), &new),
            vec![
                DeviceEvent::Removed {
                    id: "speakers".into()
                },
                DeviceEvent::Added(new.0[0].info.clone()),
            ]
        );
    }

    #[test]
    fn capture_spec_is_capped_to_48k_stereo_float() {
        let mut e = endpoint("surround", DeviceKind::Render, true);
        (e.rate, e.channels) = (192_000, 8);
        let spec = capture_spec(&e).unwrap();
        assert_eq!((spec.rate, spec.channels), (48_000, 2));
        assert_eq!(spec.format, Format::F32le);
        (e.rate, e.channels) = (44_100, 1);
        let spec = capture_spec(&e).unwrap();
        assert_eq!((spec.rate, spec.channels), (44_100, 1));
    }
}

/// Tests against a real server; run them with `scripts/test-linux-audio.sh`,
/// which provides a private one with virtual devices only.
#[cfg(test)]
mod live {
    use std::io::Write;
    use std::process::{Child, Command, Stdio};
    use std::sync::Mutex;

    use copilot_audio_core::convert::decode_to_f32;

    use super::*;

    /// Rate of the tones. Devices may use another one (44.1 kHz on PulseAudio).
    const RATE: u32 = 48_000;
    const TIMEOUT: Duration = Duration::from_secs(5);

    fn require_private_server() {
        let private = std::env::var("COPILOT_TEST_PULSE_SERVER")
            .expect("run through scripts/test-linux-audio.sh");
        assert_eq!(std::env::var("PULSE_SERVER").as_ref(), Ok(&private));
    }

    fn pactl(args: &[&str]) -> String {
        let out = Command::new("pactl").args(args).output().unwrap();
        assert!(out.status.success(), "pactl {args:?}: {out:?}");
        String::from_utf8(out.stdout).unwrap().trim().to_string()
    }

    fn null_sink(name: &str) -> String {
        pactl(&[
            "load-module",
            "module-null-sink",
            &format!("sink_name={name}"),
        ])
    }

    /// Plays a sine wave on `sink` until dropped.
    struct Tone(Child);

    impl Tone {
        fn play(sink: &str, hz: f32) -> Self {
            let mut child = Command::new("pacat")
                .args(["--playback", "--format=float32le", "--channels=1"])
                .args(["--latency-msec=50", &format!("--rate={RATE}")])
                .arg(format!("--device={sink}"))
                .stdin(Stdio::piped())
                .spawn()
                .unwrap();
            let mut stdin = child.stdin.take().unwrap();
            thread::spawn(move || {
                for i in 0u32.. {
                    let t = i as f32 / RATE as f32;
                    let v = 0.5 * (t * hz * std::f32::consts::TAU).sin();
                    if stdin.write_all(&v.to_le_bytes()).is_err() {
                        break;
                    }
                }
            });
            Self(child)
        }
    }

    impl Drop for Tone {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }

    #[derive(Default)]
    struct Captured {
        bytes: Vec<u8>,
        /// Frames delivered as data or silence.
        frames: u64,
        errors: Vec<AudioError>,
    }

    #[derive(Clone)]
    struct Probe {
        captured: Arc<Mutex<Captured>>,
        bytes_per_frame: usize,
    }

    impl CaptureSink for Probe {
        fn data(&mut self, bytes: &[u8], _at: u64) {
            let mut c = self.captured.lock().unwrap();
            c.bytes.extend_from_slice(bytes);
            c.frames += (bytes.len() / self.bytes_per_frame) as u64;
        }
        fn silence(&mut self, frames: u32) {
            self.captured.lock().unwrap().frames += u64::from(frames);
        }
        fn error(&mut self, error: AudioError) {
            self.captured.lock().unwrap().errors.push(error);
        }
    }

    struct Capture {
        stream: Box<dyn CaptureStream>,
        captured: Arc<Mutex<Captured>>,
    }

    impl Capture {
        /// Every virtual device is stereo, so a frame is 8 bytes.
        fn start(channel: Channel, selection: DeviceSelection) -> Self {
            let probe = Probe {
                captured: Arc::default(),
                bytes_per_frame: 8,
            };
            let captured = Arc::clone(&probe.captured);
            let mut stream = PulseBackend::default()
                .open(channel, &selection, Box::new(probe))
                .unwrap();
            assert_eq!(stream.format().bytes_per_frame(), 8);
            stream.start().unwrap();
            Self { stream, captured }
        }

        /// Amplitude of `hz` in what was captured since the last call.
        fn amplitude(&self, hz: f32) -> f32 {
            let bytes = std::mem::take(&mut self.captured.lock().unwrap().bytes);
            let mut samples = Vec::new();
            decode_to_f32(&bytes, &self.stream.format(), &mut samples);
            // Left channel only, and only the last half second (steady state).
            let rate = self.stream.format().sample_rate;
            let left: Vec<f32> = samples.iter().step_by(2).copied().collect();
            let tail = &left[left.len().saturating_sub(rate as usize / 2)..];
            let (mut re, mut im) = (0.0f64, 0.0f64);
            for (i, v) in tail.iter().enumerate() {
                let w = std::f64::consts::TAU * f64::from(hz) * i as f64 / f64::from(rate);
                re += f64::from(*v) * w.cos();
                im += f64::from(*v) * w.sin();
            }
            (2.0 * re.hypot(im) / tail.len().max(1) as f64) as f32
        }
    }

    fn eventually(what: &str, mut ok: impl FnMut() -> bool) {
        let deadline = Instant::now() + TIMEOUT;
        while !ok() {
            assert!(Instant::now() < deadline, "timed out: {what}");
            thread::sleep(Duration::from_millis(50));
        }
    }

    #[test]
    #[ignore = "needs a private audio server"]
    fn captures_both_channels_separately_and_follows_devices() {
        require_private_server();
        let speakers = null_sink("copilot_speakers");
        let voice = null_sink("copilot_voice");
        let mic = pactl(&[
            "load-module",
            "module-remap-source",
            "source_name=copilot_mic",
            "master=copilot_voice.monitor",
        ]);
        pactl(&["set-default-sink", "copilot_speakers"]);
        pactl(&["set-default-source", "copilot_mic"]);

        // Devices: monitors are never offered as microphones.
        let backend = PulseBackend::default();
        eventually("devices and defaults are listed", || {
            let devices = backend.list_devices().unwrap();
            let default = |kind, id: &str| {
                devices
                    .iter()
                    .any(|d| d.kind == kind && d.id == id && d.is_default)
            };
            assert!(devices.iter().all(|d| !d.id.ends_with(".monitor")));
            default(DeviceKind::Render, "copilot_speakers")
                && default(DeviceKind::Capture, "copilot_mic")
        });

        // Each channel hears its own tone and not the other one.
        let mut system = Capture::start(Channel::System, DeviceSelection::Default);
        let mut microphone = Capture::start(Channel::Microphone, DeviceSelection::Default);
        let meeting_tone = Tone::play("copilot_speakers", 440.0);
        let voice_tone = Tone::play("copilot_voice", 1_000.0);
        // PulseAudio's null sinks deliver their first audio up to 2 s late. The
        // tones have an amplitude of 0.5: less means that audio was lost.
        let mut heard = [0.0; 2];
        eventually("each channel hears its own tone", || {
            thread::sleep(Duration::from_millis(700));
            heard = [system.amplitude(440.0), microphone.amplitude(1_000.0)];
            heard.iter().all(|a| *a > 0.45)
        });
        println!("system 440 Hz {}, microphone 1 kHz {}", heard[0], heard[1]);
        thread::sleep(Duration::from_secs(1));
        assert!(system.amplitude(1_000.0) < 0.01);
        assert!(microphone.amplitude(440.0) < 0.01);
        drop((meeting_tone, voice_tone));

        // The system timeline keeps real-time pace once nothing plays.
        thread::sleep(Duration::from_millis(500));
        let frames = |c: &Capture| c.captured.lock().unwrap().frames;
        let (from, at) = (frames(&system), Instant::now());
        thread::sleep(Duration::from_secs(2));
        let rate = (frames(&system) - from) as f64 / at.elapsed().as_secs_f64();
        println!("idle system timeline: {rate:.0} frames/s");
        let expected = f64::from(system.stream.format().sample_rate);
        assert!((rate / expected - 1.0).abs() < 0.15, "{rate}");

        // Stopping is quick and clean.
        let at = Instant::now();
        assert_eq!(microphone.stream.stop(), Ok(()));
        assert!(at.elapsed() < Duration::from_millis(500));

        // Hot-plug: a new default, then the device in use disappears.
        let events = Arc::new(Mutex::new(Vec::new()));
        let log = Arc::clone(&events);
        let mut watching = PulseBackend::default();
        watching
            .watch(Arc::new(move |e| log.lock().unwrap().push(e)))
            .unwrap();
        thread::sleep(Duration::from_secs(1));
        let seen = |event: DeviceEvent| {
            let event = EngineEvent::Device(event);
            events.lock().unwrap().contains(&event)
        };
        let headset = null_sink("copilot_headset");
        pactl(&["set-default-sink", "copilot_headset"]);
        eventually("the new default is announced", || {
            seen(DeviceEvent::DefaultChanged {
                kind: DeviceKind::Render,
            })
        });
        assert!(events.lock().unwrap().iter().any(|e| matches!(
            e,
            EngineEvent::Device(DeviceEvent::Added(d)) if d.id == "copilot_headset"
        )));

        pactl(&["unload-module", &speakers]);
        eventually("the removal is announced", || {
            seen(DeviceEvent::Removed {
                id: "copilot_speakers".into(),
            })
        });
        eventually("the stream on the removed device fails", || {
            !system.captured.lock().unwrap().errors.is_empty()
        });
        assert_eq!(system.captured.lock().unwrap().errors.len(), 1);
        assert!(system.stream.stop().is_err());
        assert!(matches!(
            PulseBackend::default().open(
                Channel::System,
                &DeviceSelection::Specific("copilot_speakers".into()),
                Box::new(Probe {
                    captured: Arc::default(),
                    bytes_per_frame: 8
                }),
            ),
            Err(AudioError::DeviceNotFound(_))
        ));

        for module in [mic, voice, headset] {
            pactl(&["unload-module", &module]);
        }
    }
}
