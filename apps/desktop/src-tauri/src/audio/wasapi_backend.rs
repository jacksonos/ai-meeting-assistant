//! WASAPI implementation of `CaptureBackend` (ADR-015 points 2, 3, 7, 8).
//!
//! Every stream owns a dedicated thread that initialises COM (MTA), creates
//! the device/client objects, and runs the event-driven capture loop. All COM
//! objects live and die on that thread, so the caller's apartment (Tauri's
//! main thread is an STA) never matters. No audio is written to disk.

use std::sync::Arc;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use ::wasapi::{
    AudioCaptureClient, AudioClientProperties, Device, DeviceEnumerator, DeviceEventCallbacks,
    DeviceState, Direction, Handle, Role, StreamCategory, StreamMode, WasapiError, initialize_mta,
};
use copilot_audio_core::backend::{
    CaptureBackend, CaptureSink, CaptureStream, DeviceEvent, DeviceInfo, DeviceKind,
    DeviceSelection, EngineEvent, EventSink,
};
use copilot_audio_core::convert::InputFormat;
use copilot_audio_core::{AudioError, Channel};
use windows_sys::Win32::System::Performance::{QueryPerformanceCounter, QueryPerformanceFrequency};

use super::format::wave_format_to_input;
use super::hresult::{map_hresult, map_wasapi_error};

type WasapiRes<T> = Result<T, WasapiError>;

/// Lower bound for the event wait, so a tiny period never busy-loops.
const MIN_WAIT_MS: u32 = 20;
/// Upper bound for a stream to open before the supervisor gives up on it.
const OPEN_TIMEOUT: Duration = Duration::from_secs(5);
/// Consecutive data-less timeouts on a microphone before backing off.
const MIC_BACKOFF_AFTER: u32 = 50;
/// A non-loopback stream with no data for this long is considered failed.
const MIC_DEAD_AFTER: Duration = Duration::from_secs(5);

/// Backend options.
///
/// `Default` reproduces the historical behaviour (all options off).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct WasapiOptions {
    /// Open the MICROPHONE stream with the Windows "communications" category
    /// (`IAudioClient2::SetClientProperties` with `AudioCategory_Communications`,
    /// set before `Initialize`), so OEM/Windows voice processing (AEC, Voice
    /// Clarity, noise suppression) may apply (ADR-016 point 3).
    ///
    /// OFF by default (ADR-016). Caveat: Windows may duck (attenuate) other
    /// audio, e.g. the meeting's own playback, while a communications stream is
    /// active, depending on the user's "Communications" sound setting. System
    /// (loopback) streams are never affected. If the property cannot be set, a
    /// message is logged once and capture continues without it.
    pub communications_mode: bool,
}

/// WASAPI capture backend (shared mode, event driven, device mix format).
#[derive(Debug, Default)]
pub struct WasapiBackend {
    /// Shared with the controller; read at every `open()`.
    communications_mode: Arc<AtomicBool>,
    /// Live device-notification registration (M2 task 10); unregistered on drop.
    watcher: Option<notifications::Watcher>,
}

impl WasapiBackend {
    /// Backend whose communications-mode flag is owned by the caller and may
    /// change at any time; each `open()` reads the current value.
    pub fn with_shared_flag(communications_mode: Arc<AtomicBool>) -> Self {
        Self {
            communications_mode,
            watcher: None,
        }
    }
}

fn direction_of(kind: DeviceKind) -> Direction {
    match kind {
        DeviceKind::Render => Direction::Render,
        DeviceKind::Capture => Direction::Capture,
    }
}

/// Runs `f` on a fresh thread whose COM apartment is MTA, and returns its result.
fn run_in_mta<T, F>(f: F) -> Result<T, AudioError>
where
    T: Send,
    F: FnOnce() -> Result<T, AudioError> + Send,
{
    thread::scope(|scope| {
        scope
            .spawn(|| {
                init_com()?;
                f()
            })
            .join()
            .unwrap_or_else(|_| Err(AudioError::Backend("audio thread panicked".into())))
    })
}

/// Initialises COM (MTA) on the calling thread. It is released by the OS when the
/// thread ends; threads that call this are short-lived or owned by the stream.
fn init_com() -> Result<(), AudioError> {
    let hr = initialize_mta();
    if hr.is_err() {
        return Err(map_hresult(hr.0));
    }
    Ok(())
}

fn device_info(
    device: &Device,
    kind: DeviceKind,
    default_id: Option<&str>,
) -> WasapiRes<DeviceInfo> {
    let id = device.get_id()?;
    let name = device.get_friendlyname()?;
    let is_default = default_id == Some(id.as_str());
    Ok(DeviceInfo {
        id,
        name,
        kind,
        is_default,
    })
}

fn default_id(enumerator: &DeviceEnumerator, kind: DeviceKind) -> Option<String> {
    enumerator
        .get_default_device(direction_of(kind))
        .ok()
        .and_then(|d| d.get_id().ok())
}

fn list(enumerator: &DeviceEnumerator) -> Result<Vec<DeviceInfo>, AudioError> {
    let mut out = Vec::new();
    for kind in [DeviceKind::Render, DeviceKind::Capture] {
        let default = default_id(enumerator, kind);
        let collection = enumerator
            .get_device_collection(direction_of(kind))
            .map_err(|e| map_wasapi_error(&e))?;
        for device in &collection {
            // A device that vanishes mid-enumeration is skipped, not fatal.
            if let Ok(info) = device.and_then(|d| device_info(&d, kind, default.as_deref())) {
                out.push(info);
            }
        }
    }
    Ok(out)
}

fn resolve_device(
    enumerator: &DeviceEnumerator,
    kind: DeviceKind,
    selection: &DeviceSelection,
) -> Result<Device, AudioError> {
    match selection {
        DeviceSelection::Default => {
            enumerator
                .get_default_device(direction_of(kind))
                .map_err(|e| match map_wasapi_error(&e) {
                    // No default endpoint at all.
                    AudioError::DeviceNotFound(_) | AudioError::Backend(_) => {
                        AudioError::DeviceNotFound("default device".into())
                    }
                    other => other,
                })
        }
        DeviceSelection::Specific(id) => {
            let device = enumerator
                .get_device(id)
                .map_err(|e| match map_wasapi_error(&e) {
                    // Unknown or malformed ids surface as assorted HRESULTs.
                    AudioError::Backend(_) => AudioError::DeviceNotFound(id.clone()),
                    other => other,
                })?;
            if device.get_direction() != direction_of(kind) {
                return Err(AudioError::DeviceNotFound(id.clone()));
            }
            Ok(device)
        }
    }
}

impl CaptureBackend for WasapiBackend {
    fn list_devices(&self) -> Result<Vec<DeviceInfo>, AudioError> {
        run_in_mta(|| {
            let enumerator = DeviceEnumerator::new().map_err(|e| map_wasapi_error(&e))?;
            list(&enumerator)
        })
    }

    fn open(
        &mut self,
        channel: Channel,
        selection: &DeviceSelection,
        sink: Box<dyn CaptureSink>,
    ) -> Result<Box<dyn CaptureStream>, AudioError> {
        let selection = selection.clone();
        let options = WasapiOptions {
            communications_mode: self.communications_mode.load(Ordering::Acquire),
        };
        let stop = Arc::new(AtomicBool::new(false));
        let (ready_tx, ready_rx) = mpsc::channel::<Result<(DeviceInfo, InputFormat), AudioError>>();
        let (start_tx, start_rx) = mpsc::channel::<Sender<Result<(), AudioError>>>();

        let thread_stop = Arc::clone(&stop);
        let handle = thread::Builder::new()
            .name(format!("wasapi-{channel:?}"))
            .spawn(move || {
                let mut sink = sink;
                match setup(channel, &selection, options) {
                    Ok(mut stream) => {
                        let _ = ready_tx.send(Ok((stream.info.clone(), stream.format)));
                        // Wait for start(); a closed channel means stop()/drop before start.
                        let Ok(reply) = start_rx.recv() else {
                            return Ok(());
                        };
                        if thread_stop.load(Ordering::Acquire) {
                            let _ = reply.send(Err(AudioError::InvalidState("stopped".into())));
                            return Ok(());
                        }
                        match stream.client.start_stream() {
                            Ok(()) => {
                                let _ = reply.send(Ok(()));
                            }
                            Err(e) => {
                                let _ = reply.send(Err(map_wasapi_error(&e)));
                                return Ok(());
                            }
                        }
                        let result =
                            capture_loop(&mut stream, channel, sink.as_mut(), &thread_stop);
                        let stopped = stream.client.stop_stream();
                        result?;
                        stopped.map_err(|e| map_wasapi_error(&e))
                    }
                    Err(e) => {
                        let _ = ready_tx.send(Err(e));
                        Ok(())
                    }
                }
            })
            .map_err(|e| AudioError::Backend(format!("cannot spawn capture thread: {e}")))?;

        let (info, format) = match ready_rx.recv_timeout(OPEN_TIMEOUT) {
            Ok(Ok(v)) => v,
            Ok(Err(e)) => {
                let _ = handle.join();
                return Err(e);
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {
                // Hung driver: tell the thread to quit if it ever wakes, detach it.
                stop.store(true, Ordering::Release);
                drop(start_tx);
                drop(handle);
                return Err(AudioError::Backend("open timed out".into()));
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                let _ = handle.join();
                return Err(AudioError::Backend(
                    "capture thread ended during open".into(),
                ));
            }
        };
        Ok(Box::new(WasapiStream {
            info,
            format,
            stop,
            start_tx: Some(start_tx),
            thread: Some(handle),
        }))
    }

    /// Registers an `IMMNotificationClient` (see `notifications`). A second call
    /// replaces the previous registration (the old one is unregistered first).
    fn watch(&mut self, events: EventSink) -> Result<(), AudioError> {
        // Drop any previous watcher first so events are never delivered twice.
        self.watcher = None;
        self.watcher = Some(notifications::Watcher::start(events)?);
        Ok(())
    }
}

/// Objects owned by the capture thread.
struct Setup {
    info: DeviceInfo,
    format: InputFormat,
    client: ::wasapi::AudioClient,
    capture: AudioCaptureClient,
    event: Handle,
    /// Event wait timeout (~2 device periods).
    wait_ms: u32,
}

fn setup(
    channel: Channel,
    selection: &DeviceSelection,
    options: WasapiOptions,
) -> Result<Setup, AudioError> {
    init_com()?;
    // System audio = loopback on a RENDER endpoint; microphone = CAPTURE endpoint.
    let kind = match channel {
        Channel::System => DeviceKind::Render,
        Channel::Microphone => DeviceKind::Capture,
    };
    let w = |e: WasapiError| map_wasapi_error(&e);
    let enumerator = DeviceEnumerator::new().map_err(w)?;
    let device = resolve_device(&enumerator, kind, selection)?;
    let default = default_id(&enumerator, kind);
    let info = device_info(&device, kind, default.as_deref()).map_err(w)?;

    let mut client = device.get_iaudioclient().map_err(w)?;
    if options.communications_mode && channel == Channel::Microphone {
        // Must happen before Initialize. Best effort: never fails the stream.
        let props = AudioClientProperties::new().set_category(StreamCategory::Communications);
        if let Err(e) = client.set_properties(props) {
            static LOGGED: AtomicBool = AtomicBool::new(false);
            if !LOGGED.swap(true, Ordering::Relaxed) {
                eprintln!("wasapi: communications mode unavailable, continuing without it: {e}");
            }
        }
    }
    let mix = client.get_mixformat().map_err(w)?;
    let format = wave_format_to_input(&mix)?;
    let (period_hns, _min) = client.get_device_period().map_err(w)?;
    // Stream direction is Capture for both: on a Render device the wasapi crate
    // turns that into AUDCLNT_STREAMFLAGS_LOOPBACK.
    client
        .initialize_client(
            &mix,
            Direction::Capture,
            StreamMode::EventsShared {
                autoconvert: false,
                buffer_duration_hns: period_hns,
            },
            None,
        )
        .map_err(w)?;
    let event = client.set_get_eventhandle().map_err(w)?;
    let capture = client.get_audiocaptureclient().map_err(w)?;
    let period_ms = (period_hns.max(0) as u64 / 10_000) as u32;
    Ok(Setup {
        info,
        format,
        client,
        capture,
        event,
        wait_ms: (period_ms * 2).max(MIN_WAIT_MS),
    })
}

/// Event-driven loop; returns `Ok(())` when asked to stop. Stream failures are
/// reported once through `sink.error` and also returned.
fn capture_loop(
    s: &mut Setup,
    channel: Channel,
    sink: &mut dyn CaptureSink,
    stop: &AtomicBool,
) -> Result<(), AudioError> {
    let bytes_per_frame = s.format.bytes_per_frame();
    let rate = u64::from(s.format.sample_rate);
    let mut buf: Vec<u8> = Vec::new();
    // End of the timeline already delivered (data or silence).
    let mut last_emit = Instant::now();
    // Microphone watchdog (wasapi 0.28 maps WAIT_FAILED to `EventTimeout`).
    let mut idle_waits: u32 = 0;
    let mut last_data = Instant::now();

    while !stop.load(Ordering::Acquire) {
        match s.event.wait_for_event(s.wait_ms) {
            Ok(()) => {
                let delivered = match drain(&s.capture, bytes_per_frame, &mut buf, sink) {
                    Ok(n) => n,
                    Err(e) => {
                        let err = map_wasapi_error(&e);
                        sink.error(err.clone());
                        return Err(err);
                    }
                };
                if delivered > 0 {
                    idle_waits = 0;
                    last_data = Instant::now();
                    // Advance only by what was actually delivered.
                    last_emit += Duration::from_nanos(delivered * 1_000_000_000 / rate);
                    // Never let the reference run ahead of real time.
                    last_emit = last_emit.min(Instant::now());
                }
            }
            Err(WasapiError::EventTimeout) => {
                // Loopback delivers no packets while nothing renders (ADR-015 point 8):
                // fill the timeline with silence based on elapsed time.
                if channel == Channel::System {
                    let elapsed = last_emit.elapsed();
                    let frames = (elapsed.as_nanos() * u128::from(rate) / 1_000_000_000) as u64;
                    if frames > 0 {
                        sink.silence(frames.min(u64::from(u32::MAX)) as u32);
                        // Advance by exactly the emitted duration to avoid drift.
                        last_emit += Duration::from_nanos(frames * 1_000_000_000 / rate);
                    }
                } else {
                    idle_waits = idle_waits.saturating_add(1);
                    if last_data.elapsed() > MIC_DEAD_AFTER && idle_waits > MIC_BACKOFF_AFTER {
                        let err = AudioError::Backend("capture event wait keeps failing".into());
                        sink.error(err.clone());
                        return Err(err);
                    }
                    if idle_waits > MIC_BACKOFF_AFTER {
                        // Avoid a busy loop if the wait returns immediately.
                        thread::sleep(Duration::from_millis(10));
                    }
                }
            }
            Err(e) => {
                let err = map_wasapi_error(&e);
                sink.error(err.clone());
                return Err(err);
            }
        }
    }
    Ok(())
}

/// Reads every packet currently available and forwards it to the sink.
/// Returns the number of frames delivered (data or silence).
fn drain(
    capture: &AudioCaptureClient,
    bytes_per_frame: usize,
    buf: &mut Vec<u8>,
    sink: &mut dyn CaptureSink,
) -> WasapiRes<u64> {
    let mut delivered: u64 = 0;
    while let Some(frames) = capture.get_next_packet_size()? {
        if frames == 0 {
            break;
        }
        buf.resize(frames as usize * bytes_per_frame, 0);
        let (read, info) = capture.read_from_device(buf)?;
        if read == 0 {
            break;
        }
        if info.flags.data_discontinuity {
            sink.discontinuity();
        }
        delivered += u64::from(read);
        if info.flags.silent {
            sink.silence(read);
        } else {
            // `timestamp` is the QPC position in 100 ns units; fall back to QPC now.
            let at_ns = if info.flags.timestamp_error || info.timestamp == 0 {
                qpc_now_ns()
            } else {
                info.timestamp.saturating_mul(100)
            };
            sink.data(&buf[..read as usize * bytes_per_frame], at_ns);
        }
    }
    Ok(delivered)
}

/// Current QueryPerformanceCounter value in nanoseconds (same clock as WASAPI's
/// capture timestamps).
fn qpc_now_ns() -> u64 {
    static FREQ: OnceLock<u64> = OnceLock::new();
    let freq = *FREQ.get_or_init(|| {
        let mut f: i64 = 0;
        // SAFETY: `f` is a valid out pointer for the duration of the call.
        unsafe { QueryPerformanceFrequency(&mut f) };
        f.max(1) as u64
    });
    let mut c: i64 = 0;
    // SAFETY: `c` is a valid out pointer for the duration of the call.
    unsafe { QueryPerformanceCounter(&mut c) };
    (c.max(0) as u128 * 1_000_000_000 / u128::from(freq)) as u64
}

struct WasapiStream {
    info: DeviceInfo,
    format: InputFormat,
    stop: Arc<AtomicBool>,
    start_tx: Option<Sender<Sender<Result<(), AudioError>>>>,
    thread: Option<JoinHandle<Result<(), AudioError>>>,
}

impl CaptureStream for WasapiStream {
    fn start(&mut self) -> Result<(), AudioError> {
        let tx = self
            .start_tx
            .take()
            .ok_or_else(|| AudioError::InvalidState("stream already started or stopped".into()))?;
        let (reply_tx, reply_rx): (_, Receiver<Result<(), AudioError>>) = mpsc::channel();
        tx.send(reply_tx)
            .map_err(|_| AudioError::InvalidState("capture thread has ended".into()))?;
        reply_rx
            .recv()
            .unwrap_or_else(|_| Err(AudioError::InvalidState("capture thread has ended".into())))
    }

    fn stop(&mut self) -> Result<(), AudioError> {
        self.stop.store(true, Ordering::Release);
        // Dropping the sender unblocks a thread that was never started.
        self.start_tx = None;
        match self.thread.take() {
            // The loop notices the flag within one wait timeout (~2 periods).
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

impl Drop for WasapiStream {
    fn drop(&mut self) {
        let _ = self.stop();
    }
}

/// Device hot-plug / default-change notifications (ADR-015 point 8).
///
/// Threading: the OS invokes `IMMNotificationClient` callbacks on its own
/// thread and they must not call back into the enumerator. The callbacks
/// therefore only push a small message into a channel. A dedicated watcher
/// thread (COM MTA) owns the enumerator and the registration, resolves device
/// names, and calls the `EventSink`.
///
/// Roles: of the three `ERole`s only `eConsole` is forwarded for default-device
/// changes. Windows fires one notification per role, so forwarding all would
/// triple the events; the engine only cares that the default of a kind changed.
mod notifications {
    use super::*;

    /// Message from the OS callbacks to the watcher thread.
    enum Msg {
        Added(String),
        Removed(String),
        State(String, DeviceState),
        DefaultChanged(Direction),
        Stop,
    }

    /// Owns the watcher thread; dropping it unregisters the notifications.
    #[derive(Debug)]
    pub(super) struct Watcher {
        tx: Sender<Msg>,
        thread: Option<JoinHandle<()>>,
    }

    impl std::fmt::Debug for Msg {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.write_str("Msg")
        }
    }

    pub(super) fn is_active(state: &DeviceState) -> bool {
        matches!(state, DeviceState::Active)
    }

    pub(super) fn kind_of(direction: Direction) -> DeviceKind {
        match direction {
            Direction::Render => DeviceKind::Render,
            Direction::Capture => DeviceKind::Capture,
        }
    }

    /// Only the console role is forwarded (see module docs).
    pub(super) fn is_forwarded_role(role: &Role) -> bool {
        matches!(role, Role::Console)
    }

    impl Watcher {
        pub(super) fn start(events: EventSink) -> Result<Self, AudioError> {
            let (tx, rx) = mpsc::channel::<Msg>();
            let (ready_tx, ready_rx) = mpsc::channel::<Result<(), AudioError>>();
            let cb_tx = tx.clone();
            let thread = thread::Builder::new()
                .name("wasapi-watch".into())
                .spawn(move || run(rx, cb_tx, events, ready_tx))
                .map_err(|e| AudioError::Backend(format!("cannot spawn watcher thread: {e}")))?;
            match ready_rx.recv() {
                Ok(Ok(())) => Ok(Self {
                    tx,
                    thread: Some(thread),
                }),
                Ok(Err(e)) => {
                    let _ = thread.join();
                    Err(e)
                }
                Err(_) => {
                    let _ = thread.join();
                    Err(AudioError::Backend(
                        "watcher thread ended during setup".into(),
                    ))
                }
            }
        }
    }

    impl Drop for Watcher {
        fn drop(&mut self) {
            let _ = self.tx.send(Msg::Stop);
            if let Some(t) = self.thread.take() {
                let _ = t.join();
            }
        }
    }

    fn run(
        rx: Receiver<Msg>,
        cb_tx: Sender<Msg>,
        events: EventSink,
        ready: Sender<Result<(), AudioError>>,
    ) {
        let setup =
            || -> Result<(DeviceEnumerator, ::wasapi::DeviceEventRegistration), AudioError> {
                init_com()?;
                let enumerator = DeviceEnumerator::new().map_err(|e| map_wasapi_error(&e))?;
                let mut cbs = DeviceEventCallbacks::new();
                // Each callback only forwards; a closed channel (shutdown) is ignored.
                let t = cb_tx.clone();
                cbs.set_device_added_callback(move |id| {
                    let _ = t.send(Msg::Added(id));
                });
                let t = cb_tx.clone();
                cbs.set_device_removed_callback(move |id| {
                    let _ = t.send(Msg::Removed(id));
                });
                let t = cb_tx.clone();
                cbs.set_device_state_callback(move |id, state| {
                    let _ = t.send(Msg::State(id, state));
                });
                let t = cb_tx;
                cbs.set_default_device_callback(move |dir, role, _id| {
                    if is_forwarded_role(&role) {
                        let _ = t.send(Msg::DefaultChanged(dir));
                    }
                });
                let reg = enumerator
                    .register_notification_callback(cbs)
                    .map_err(|e| map_wasapi_error(&e))?;
                Ok((enumerator, reg))
            };
        let (enumerator, registration) = match setup() {
            Ok(v) => {
                let _ = ready.send(Ok(()));
                v
            }
            Err(e) => {
                let _ = ready.send(Err(e));
                return;
            }
        };

        while let Ok(msg) = rx.recv() {
            let event = match msg {
                Msg::Stop => break,
                Msg::Removed(id) => DeviceEvent::Removed { id },
                Msg::State(id, state) => DeviceEvent::StateChanged {
                    active: is_active(&state),
                    id,
                },
                Msg::DefaultChanged(dir) => DeviceEvent::DefaultChanged { kind: kind_of(dir) },
                Msg::Added(id) => {
                    // Name/kind lookup happens here, off the OS callback thread. A
                    // device that already vanished is skipped (a Removed follows).
                    let Ok(device) = enumerator.get_device(&id) else {
                        continue;
                    };
                    let kind = kind_of(device.get_direction());
                    let name = device.get_friendlyname().unwrap_or_else(|_| id.clone());
                    DeviceEvent::Added(DeviceInfo {
                        id,
                        name,
                        kind,
                        is_default: false,
                    })
                }
            };
            events(EngineEvent::Device(event));
        }
        // Unregister before the enumerator goes away.
        drop(registration);
        drop(enumerator);
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn state_maps_to_active() {
            assert!(is_active(&DeviceState::Active));
            assert!(!is_active(&DeviceState::Disabled));
            assert!(!is_active(&DeviceState::NotPresent));
            assert!(!is_active(&DeviceState::Unplugged));
        }

        #[test]
        fn direction_maps_to_kind() {
            assert_eq!(kind_of(Direction::Render), DeviceKind::Render);
            assert_eq!(kind_of(Direction::Capture), DeviceKind::Capture);
        }

        #[test]
        fn only_console_role_forwarded() {
            assert!(is_forwarded_role(&Role::Console));
            assert!(!is_forwarded_role(&Role::Multimedia));
            assert!(!is_forwarded_role(&Role::Communications));
        }
    }
}
