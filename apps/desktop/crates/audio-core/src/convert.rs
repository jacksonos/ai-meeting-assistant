//! Input sample formats. Decoding and downmix are implemented in M2 task 2.

/// Sample encoding of a capture buffer (covers WASAPI mix formats).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SampleKind {
    /// 16-bit signed integer PCM.
    I16,
    /// 24-bit PCM in the high bytes of a 32-bit container.
    I24In32,
    /// 32-bit signed integer PCM.
    I32,
    /// 32-bit IEEE float.
    F32,
}

impl SampleKind {
    /// Bytes occupied by one sample.
    pub fn bytes_per_sample(&self) -> usize {
        match self {
            Self::I16 => 2,
            Self::I24In32 | Self::I32 | Self::F32 => 4,
        }
    }
}

/// Format of raw buffers delivered by a capture backend.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InputFormat {
    pub sample_rate: u32,
    pub channels: u16,
    pub kind: SampleKind,
}

impl InputFormat {
    /// Bytes in one interleaved frame (all channels).
    pub fn bytes_per_frame(&self) -> usize {
        self.channels as usize * self.kind.bytes_per_sample()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stereo_f32_is_8_bytes_per_frame() {
        let f = InputFormat {
            sample_rate: 48_000,
            channels: 2,
            kind: SampleKind::F32,
        };
        assert_eq!(f.bytes_per_frame(), 8);
    }
}
