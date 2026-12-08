//! Capture backend abstraction (WASAPI on Windows, fakes in tests).

use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::convert::InputFormat;
use crate::{AudioError, Channel};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DeviceKind {
    Render,
    Capture,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DeviceInfo {
    pub id: String,
    pub name: String,
    pub kind: DeviceKind,
    pub is_default: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", tag = "kind", content = "id")]
pub enum DeviceSelection {
    #[default]
    Default,
    Specific(String),
}

/// Receives data from a capture thread. Called from the backend's thread.
pub trait CaptureSink: Send {
    /// Raw interleaved buffer in the stream's `InputFormat`.
    fn data(&mut self, bytes: &[u8], captured_at_ns: u64);
    /// `frames` input frames of silence (e.g. loopback with no render activity).
    fn silence(&mut self, frames: u32);
    /// The stream failed and will deliver no more data.
    fn error(&mut self, error: AudioError);
    /// The device reported a gap or glitch in the captured data
    /// (e.g. `AUDCLNT_BUFFERFLAGS_DATA_DISCONTINUITY`). The next frame
    /// should be marked as a discontinuity.
    fn discontinuity(&mut self) {}
}

/// An opened capture stream.
pub trait CaptureStream: Send {
    fn start(&mut self) -> Result<(), AudioError>;
    fn stop(&mut self) -> Result<(), AudioError>;
    fn device(&self) -> &DeviceInfo;
    fn format(&self) -> InputFormat;
}

/// Callback used by backends to report device events.
pub type EventSink = Arc<dyn Fn(EngineEvent) + Send + Sync>;

/// Source of devices and capture streams.
pub trait CaptureBackend: Send {
    fn list_devices(&self) -> Result<Vec<DeviceInfo>, AudioError>;
    /// Opens a stream for `channel` (System = render loopback, Microphone = capture).
    fn open(
        &mut self,
        channel: Channel,
        selection: &DeviceSelection,
        sink: Box<dyn CaptureSink>,
    ) -> Result<Box<dyn CaptureStream>, AudioError>;
    /// Starts reporting device changes through `events`.
    fn watch(&mut self, events: EventSink) -> Result<(), AudioError>;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DeviceEvent {
    Added(DeviceInfo),
    Removed { id: String },
    StateChanged { id: String, active: bool },
    DefaultChanged { kind: DeviceKind },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EngineCommand {
    StartListening,
    StopListening,
    SetPaused(bool),
    SetChannelEnabled {
        channel: Channel,
        enabled: bool,
    },
    SelectDevice {
        channel: Channel,
        selection: DeviceSelection,
    },
}

/// Input to the supervisor reducer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EngineEvent {
    Device(DeviceEvent),
    StreamError { channel: Channel, error: AudioError },
    Command(EngineCommand),
}
