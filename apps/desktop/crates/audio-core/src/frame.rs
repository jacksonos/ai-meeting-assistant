//! Output audio frame.

use crate::Channel;

/// One mono PCM16 frame at the output sample rate.
#[derive(Debug, Clone, PartialEq)]
pub struct AudioFrame {
    pub channel: Channel,
    pub seq: u64,
    pub captured_at_ns: u64,
    pub sample_rate: u32,
    pub samples: Box<[i16]>,
    pub speech: bool,
    /// True when audio was lost or silence-filled before this frame.
    pub discontinuity: bool,
}
