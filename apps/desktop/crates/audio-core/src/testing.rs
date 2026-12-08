//! FakeBackend and SyntheticSource (feature `testing`).
//!
//! The fake mimics the real backend's constraint that a stream cannot be
//! restarted after `stop()`.

use std::f32::consts::TAU;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use crate::backend::{CaptureBackend, CaptureSink, CaptureStream, EventSink};
use crate::convert::{InputFormat, SampleKind};
use crate::{
    AudioError, Channel, DeviceEvent, DeviceInfo, DeviceKind, DeviceSelection, EngineEvent,
};

/// Duration of each generated chunk.
pub const CHUNK_MS: u64 = 10;

/// Shape of the generated signal.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Waveform {
    Sine {
        freq_hz: f32,
        amplitude: f32,
    },
    Noise {
        amplitude: f32,
    },
    /// Delivered through `CaptureSink::silence`, like loopback without activity.
    Silence,
    /// 600 ms of amplitude-modulated harmonics followed by 400 ms of silence.
    SpeechLike {
        amplitude: f32,
    },
}

/// Deterministic audio generator producing interleaved little-endian bytes.
#[derive(Debug, Clone)]
pub struct SyntheticSource {
    format: InputFormat,
    waveform: Waveform,
    position: u64,
    rng: u32,
}

impl SyntheticSource {
    pub fn new(format: InputFormat, waveform: Waveform) -> Self {
        Self {
            format,
            waveform,
            position: 0,
            rng: 0x1234_5678,
        }
    }

    pub fn format(&self) -> InputFormat {
        self.format
    }

    pub fn waveform(&self) -> Waveform {
        self.waveform
    }

    fn noise(&mut self) -> f32 {
        // xorshift32 mapped to [-1, 1).
        self.rng ^= self.rng << 13;
        self.rng ^= self.rng >> 17;
        self.rng ^= self.rng << 5;
        (self.rng as f32 / u32::MAX as f32) * 2.0 - 1.0
    }

    fn sample(&mut self) -> f32 {
        let rate = self.format.sample_rate.max(1) as f32;
        let t = self.position as f32 / rate;
        self.position += 1;
        match self.waveform {
            Waveform::Sine { freq_hz, amplitude } => amplitude * (TAU * freq_hz * t).sin(),
            Waveform::Noise { amplitude } => amplitude * self.noise(),
            Waveform::Silence => 0.0,
            Waveform::SpeechLike { amplitude } => {
                let phase = t % 1.0;
                if phase >= 0.6 {
                    return 0.0;
                }
                let env = 0.6 + 0.4 * (TAU * 4.0 * t).sin();
                let v = (TAU * 140.0 * t).sin()
                    + 0.5 * (TAU * 280.0 * t).sin()
                    + 0.25 * (TAU * 560.0 * t).sin();
                amplitude * env * v / 1.75
            }
        }
    }

    /// Appends `frames` input frames (all channels identical) to `out`.
    pub fn fill(&mut self, frames: usize, out: &mut Vec<u8>) {
        for _ in 0..frames {
            let v = self.sample().clamp(-1.0, 1.0);
            for _ in 0..self.format.channels {
                match self.format.kind {
                    SampleKind::I16 => out.extend_from_slice(&((v * 32767.0) as i16).to_le_bytes()),
                    SampleKind::I24In32 => {
                        let x = ((v * 8_388_607.0) as i32) << 8;
                        out.extend_from_slice(&x.to_le_bytes());
                    }
                    SampleKind::I32 => out.extend_from_slice(
                        &((f64::from(v) * 2_147_483_647.0) as i32).to_le_bytes(),
                    ),
                    SampleKind::F32 => out.extend_from_slice(&v.to_le_bytes()),
                }
            }
        }
    }
}

fn idx(c: Channel) -> usize {
    match c {
        Channel::System => 0,
        Channel::Microphone => 1,
    }
}

fn kind_of(c: Channel) -> DeviceKind {
    match c {
        Channel::System => DeviceKind::Render,
        Channel::Microphone => DeviceKind::Capture,
    }
}

struct StreamCtl {
    pending_error: Mutex<Option<AudioError>>,
}

struct Shared {
    devices: Mutex<Vec<DeviceInfo>>,
    inactive: Mutex<Vec<String>>,
    watcher: Mutex<Option<EventSink>>,
    opens: [AtomicU32; 2],
    closes: [AtomicU32; 2],
    open_attempts: [AtomicU32; 2],
    fail_opens: AtomicU32,
    live: Mutex<[Option<Arc<StreamCtl>>; 2]>,
    formats: Mutex<[InputFormat; 2]>,
    waves: Mutex<[Waveform; 2]>,
    epoch: Instant,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// Backend generating synthetic audio in real time.
pub struct FakeBackend {
    shared: Arc<Shared>,
}

/// Cloneable control handle of a [`FakeBackend`].
#[derive(Clone)]
pub struct FakeHandle {
    shared: Arc<Shared>,
}

/// Default fake format: 48 kHz stereo f32.
pub fn default_format() -> InputFormat {
    InputFormat {
        sample_rate: 48_000,
        channels: 2,
        kind: SampleKind::F32,
    }
}

/// Convenience constructor for a device.
pub fn device(id: &str, kind: DeviceKind, is_default: bool) -> DeviceInfo {
    DeviceInfo {
        id: id.into(),
        name: format!("Fake {id}"),
        kind,
        is_default,
    }
}

impl FakeBackend {
    /// Backend with the given devices, 48 kHz stereo f32 and speech-like audio.
    pub fn new(devices: Vec<DeviceInfo>) -> Self {
        let wave = Waveform::SpeechLike { amplitude: 0.5 };
        Self {
            shared: Arc::new(Shared {
                devices: Mutex::new(devices),
                inactive: Mutex::new(Vec::new()),
                watcher: Mutex::new(None),
                opens: Default::default(),
                closes: Default::default(),
                open_attempts: Default::default(),
                fail_opens: AtomicU32::new(0),
                live: Mutex::new([None, None]),
                formats: Mutex::new([default_format(); 2]),
                waves: Mutex::new([wave; 2]),
                epoch: Instant::now(),
            }),
        }
    }

    /// One default render and one default capture device.
    pub fn with_default_devices() -> Self {
        Self::new(vec![
            device("speakers", DeviceKind::Render, true),
            device("mic", DeviceKind::Capture, true),
        ])
    }

    pub fn with_format(self, channel: Channel, format: InputFormat) -> Self {
        lock(&self.shared.formats)[idx(channel)] = format;
        self
    }

    pub fn with_waveform(self, channel: Channel, waveform: Waveform) -> Self {
        lock(&self.shared.waves)[idx(channel)] = waveform;
        self
    }

    pub fn handle(&self) -> FakeHandle {
        FakeHandle {
            shared: Arc::clone(&self.shared),
        }
    }
}

impl FakeHandle {
    /// Applies the event to the device list and forwards it to the watcher.
    pub fn emit(&self, event: DeviceEvent) {
        match &event {
            DeviceEvent::Added(info) => {
                let mut d = lock(&self.shared.devices);
                d.retain(|x| x.id != info.id);
                d.push(info.clone());
                lock(&self.shared.inactive).retain(|x| *x != info.id);
            }
            DeviceEvent::Removed { id } => lock(&self.shared.devices).retain(|x| x.id != *id),
            DeviceEvent::StateChanged { id, active } => {
                let mut i = lock(&self.shared.inactive);
                i.retain(|x| x != id);
                if !active {
                    i.push(id.clone());
                }
            }
            DeviceEvent::DefaultChanged { .. } => {}
        }
        let w = lock(&self.shared.watcher).clone();
        if let Some(w) = w {
            w(EngineEvent::Device(event));
        }
    }

    pub fn add_device(&self, info: DeviceInfo) {
        self.emit(DeviceEvent::Added(info));
    }

    pub fn remove_device(&self, id: &str) {
        self.emit(DeviceEvent::Removed { id: id.into() });
    }

    /// Makes `id` the default of its kind and emits `DefaultChanged`.
    pub fn set_default(&self, id: &str) {
        let kind = {
            let mut d = lock(&self.shared.devices);
            let Some(kind) = d.iter().find(|x| x.id == id).map(|x| x.kind) else {
                return;
            };
            for x in d.iter_mut().filter(|x| x.kind == kind) {
                x.is_default = x.id == id;
            }
            kind
        };
        self.emit(DeviceEvent::DefaultChanged { kind });
    }

    /// Makes the running stream of `channel` fail on its next chunk.
    pub fn inject_stream_error(&self, channel: Channel, error: AudioError) {
        if let Some(ctl) = &lock(&self.shared.live)[idx(channel)] {
            *lock(&ctl.pending_error) = Some(error);
        }
    }

    /// Format used by streams opened from now on (running streams keep theirs).
    pub fn set_format(&self, channel: Channel, format: InputFormat) {
        lock(&self.shared.formats)[idx(channel)] = format;
    }

    /// Makes the next `n` `open` calls fail with `DeviceUnavailable`.
    pub fn fail_next_opens(&self, n: u32) {
        self.shared.fail_opens.store(n, Ordering::SeqCst);
    }

    /// Nanoseconds on the clock used for synthetic capture timestamps.
    pub fn now_ns(&self) -> u64 {
        self.shared.epoch.elapsed().as_nanos() as u64
    }

    /// Successful opens so far.
    pub fn opens(&self, channel: Channel) -> u32 {
        self.shared.opens[idx(channel)].load(Ordering::SeqCst)
    }

    /// Streams stopped or dropped so far.
    pub fn closes(&self, channel: Channel) -> u32 {
        self.shared.closes[idx(channel)].load(Ordering::SeqCst)
    }

    /// `open` calls so far, failed ones included.
    pub fn open_attempts(&self, channel: Channel) -> u32 {
        self.shared.open_attempts[idx(channel)].load(Ordering::SeqCst)
    }

    /// Streams currently open (opened and not yet closed).
    pub fn open_streams(&self, channel: Channel) -> u32 {
        self.opens(channel).saturating_sub(self.closes(channel))
    }
}

fn resolve(
    shared: &Shared,
    channel: Channel,
    sel: &DeviceSelection,
) -> Result<DeviceInfo, AudioError> {
    let devices = lock(&shared.devices);
    let inactive = lock(&shared.inactive);
    let kind = kind_of(channel);
    let usable = |d: &&DeviceInfo| d.kind == kind && !inactive.contains(&d.id);
    let found = match sel {
        DeviceSelection::Default => devices
            .iter()
            .filter(usable)
            .find(|d| d.is_default)
            .or_else(|| devices.iter().find(usable)),
        DeviceSelection::Specific(id) => devices.iter().filter(usable).find(|d| d.id == *id),
    };
    found.cloned().ok_or_else(|| {
        AudioError::DeviceNotFound(match sel {
            DeviceSelection::Default => "default".into(),
            DeviceSelection::Specific(id) => id.clone(),
        })
    })
}

impl CaptureBackend for FakeBackend {
    fn list_devices(&self) -> Result<Vec<DeviceInfo>, AudioError> {
        Ok(lock(&self.shared.devices).clone())
    }

    fn open(
        &mut self,
        channel: Channel,
        selection: &DeviceSelection,
        sink: Box<dyn CaptureSink>,
    ) -> Result<Box<dyn CaptureStream>, AudioError> {
        let i = idx(channel);
        self.shared.open_attempts[i].fetch_add(1, Ordering::SeqCst);
        let injected = self
            .shared
            .fail_opens
            .try_update(Ordering::SeqCst, Ordering::SeqCst, |n| n.checked_sub(1))
            .is_ok();
        if injected {
            return Err(AudioError::DeviceUnavailable(
                "injected open failure".into(),
            ));
        }
        let info = resolve(&self.shared, channel, selection)?;
        let format = lock(&self.shared.formats)[i];
        let waveform = lock(&self.shared.waves)[i];
        let ctl = Arc::new(StreamCtl {
            pending_error: Mutex::new(None),
        });
        lock(&self.shared.live)[i] = Some(Arc::clone(&ctl));
        self.shared.opens[i].fetch_add(1, Ordering::SeqCst);
        Ok(Box::new(FakeStream {
            shared: Arc::clone(&self.shared),
            channel,
            info,
            format,
            ctl,
            parts: Some((sink, SyntheticSource::new(format, waveform))),
            stop: Arc::new(AtomicBool::new(false)),
            thread: None,
            closed: false,
        }))
    }

    fn watch(&mut self, events: EventSink) -> Result<(), AudioError> {
        *lock(&self.shared.watcher) = Some(events);
        Ok(())
    }
}

/// Stream returned by [`FakeBackend::open`].
pub struct FakeStream {
    shared: Arc<Shared>,
    channel: Channel,
    info: DeviceInfo,
    format: InputFormat,
    ctl: Arc<StreamCtl>,
    parts: Option<(Box<dyn CaptureSink>, SyntheticSource)>,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
    closed: bool,
}

impl FakeStream {
    fn close(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
        if !self.closed {
            self.closed = true;
            self.shared.closes[idx(self.channel)].fetch_add(1, Ordering::SeqCst);
            let mut live = lock(&self.shared.live);
            if live[idx(self.channel)]
                .as_ref()
                .is_some_and(|c| Arc::ptr_eq(c, &self.ctl))
            {
                live[idx(self.channel)] = None;
            }
        }
    }
}

impl CaptureStream for FakeStream {
    fn start(&mut self) -> Result<(), AudioError> {
        let Some((mut sink, mut source)) = self.parts.take() else {
            return Err(AudioError::InvalidState(
                "stream cannot be restarted".into(),
            ));
        };
        let stop = Arc::clone(&self.stop);
        let ctl = Arc::clone(&self.ctl);
        let epoch = self.shared.epoch;
        let frames = (self.format.sample_rate as u64 * CHUNK_MS / 1000) as usize;
        let silent = source.waveform() == Waveform::Silence;
        self.thread = Some(std::thread::spawn(move || {
            let chunk = Duration::from_millis(CHUNK_MS);
            let mut next = Instant::now();
            let mut buf = Vec::new();
            while !stop.load(Ordering::SeqCst) {
                if let Some(e) = lock(&ctl.pending_error).take() {
                    sink.error(e);
                    return;
                }
                let ts = epoch.elapsed().as_nanos() as u64;
                if silent {
                    sink.silence(frames as u32);
                } else {
                    buf.clear();
                    source.fill(frames, &mut buf);
                    sink.data(&buf, ts);
                }
                next += chunk;
                let now = Instant::now();
                if next > now {
                    std::thread::sleep(next - now);
                } else {
                    next = now;
                }
            }
        }));
        Ok(())
    }

    fn stop(&mut self) -> Result<(), AudioError> {
        self.close();
        Ok(())
    }

    fn device(&self) -> &DeviceInfo {
        &self.info
    }

    fn format(&self) -> InputFormat {
        self.format
    }
}

impl Drop for FakeStream {
    fn drop(&mut self) {
        self.close();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn source_fill_sizes_and_silence_flags() {
        let mut s = SyntheticSource::new(
            default_format(),
            Waveform::Sine {
                freq_hz: 440.0,
                amplitude: 0.5,
            },
        );
        let mut out = Vec::new();
        s.fill(480, &mut out);
        assert_eq!(out.len(), 480 * 2 * 4);
        assert!(
            out.chunks(4)
                .any(|c| f32::from_le_bytes(c.try_into().unwrap()).abs() > 0.1)
        );
    }

    #[test]
    fn stream_cannot_restart() {
        struct Null;
        impl CaptureSink for Null {
            fn data(&mut self, _: &[u8], _: u64) {}
            fn silence(&mut self, _: u32) {}
            fn error(&mut self, _: AudioError) {}
        }
        let mut b = FakeBackend::with_default_devices();
        let h = b.handle();
        let mut st = b
            .open(Channel::System, &DeviceSelection::Default, Box::new(Null))
            .unwrap();
        st.start().unwrap();
        st.stop().unwrap();
        assert!(st.start().is_err());
        assert_eq!(
            (h.opens(Channel::System), h.closes(Channel::System)),
            (1, 1)
        );
    }
}
