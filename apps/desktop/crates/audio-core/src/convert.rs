//! Input sample formats, decoding to f32, downmix and f32 -> i16 conversion.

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

/// Decodes interleaved little-endian samples into f32 in [-1, 1].
///
/// `out` is cleared first. A trailing partial frame is ignored.
pub fn decode_to_f32(bytes: &[u8], format: &InputFormat, out: &mut Vec<f32>) {
    out.clear();
    let frame = format.bytes_per_frame();
    if frame == 0 {
        return;
    }
    let usable = bytes.len() / frame * frame;
    let bytes = &bytes[..usable];
    match format.kind {
        SampleKind::I16 => out.extend(
            bytes
                .as_chunks::<2>()
                .0
                .iter()
                .map(|c| f32::from(i16::from_le_bytes(*c)) / 32768.0),
        ),
        SampleKind::I24In32 => out.extend(bytes.as_chunks::<4>().0.iter().map(|c| {
            let v = i32::from_le_bytes(*c) >> 8;
            v as f32 / 8_388_608.0
        })),
        SampleKind::I32 => out.extend(
            bytes
                .as_chunks::<4>()
                .0
                .iter()
                .map(|c| (f64::from(i32::from_le_bytes(*c)) / 2_147_483_648.0) as f32),
        ),
        SampleKind::F32 => out.extend(
            bytes
                .as_chunks::<4>()
                .0
                .iter()
                .map(|c| f32::from_le_bytes(*c)),
        ),
    }
}

/// Averages interleaved channels into mono. `out` is cleared first.
pub fn downmix_to_mono(interleaved: &[f32], channels: u16, out: &mut Vec<f32>) {
    out.clear();
    let ch = usize::from(channels);
    if ch <= 1 {
        out.extend_from_slice(interleaved);
        return;
    }
    let inv = 1.0 / ch as f32;
    out.extend(
        interleaved
            .chunks_exact(ch)
            .map(|f| f.iter().sum::<f32>() * inv),
    );
}

/// Converts f32 to i16 with saturation; NaN maps to 0.
pub fn f32_to_i16(sample: f32) -> i16 {
    if sample.is_nan() {
        return 0;
    }
    (sample.clamp(-1.0, 1.0) * 32767.0).round() as i16
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fmt(channels: u16, kind: SampleKind) -> InputFormat {
        InputFormat {
            sample_rate: 48_000,
            channels,
            kind,
        }
    }

    #[test]
    fn stereo_f32_is_8_bytes_per_frame() {
        assert_eq!(fmt(2, SampleKind::F32).bytes_per_frame(), 8);
    }

    #[test]
    fn decodes_i16() {
        let mut b = Vec::new();
        for v in [i16::MIN, 0, 16384, i16::MAX] {
            b.extend_from_slice(&v.to_le_bytes());
        }
        let mut out = vec![9.0];
        decode_to_f32(&b, &fmt(1, SampleKind::I16), &mut out);
        assert_eq!(out.len(), 4);
        assert_eq!(out[0], -1.0);
        assert_eq!(out[1], 0.0);
        assert_eq!(out[2], 0.5);
        assert!((out[3] - 1.0).abs() < 1e-4);
    }

    #[test]
    fn decodes_i24_in_32_with_sign() {
        let mut b = Vec::new();
        for v in [i32::MIN, 0x4000_0000, -0x4000_0000, 0x7FFF_FF00] {
            b.extend_from_slice(&v.to_le_bytes());
        }
        let mut out = Vec::new();
        decode_to_f32(&b, &fmt(1, SampleKind::I24In32), &mut out);
        assert_eq!(out[0], -1.0);
        assert_eq!(out[1], 0.5);
        assert_eq!(out[2], -0.5);
        assert!(out[3] > 0.9999 && out[3] < 1.0);
    }

    #[test]
    fn decodes_i32() {
        let mut b = Vec::new();
        for v in [i32::MIN, 0, 0x4000_0000, i32::MAX] {
            b.extend_from_slice(&v.to_le_bytes());
        }
        let mut out = Vec::new();
        decode_to_f32(&b, &fmt(1, SampleKind::I32), &mut out);
        assert_eq!(out[0], -1.0);
        assert_eq!(out[1], 0.0);
        assert_eq!(out[2], 0.5);
        assert!((out[3] - 1.0).abs() < 1e-6);
    }

    #[test]
    fn decodes_f32_and_ignores_partial_frame() {
        let mut b = Vec::new();
        for v in [-1.0f32, 0.25, 0.5, -0.5] {
            b.extend_from_slice(&v.to_le_bytes());
        }
        b.extend_from_slice(&[1, 2, 3]); // partial
        let mut out = Vec::new();
        decode_to_f32(&b, &fmt(2, SampleKind::F32), &mut out);
        assert_eq!(out, vec![-1.0, 0.25, 0.5, -0.5]);
        b.truncate(12); // 1.5 frames
        decode_to_f32(&b, &fmt(2, SampleKind::F32), &mut out);
        assert_eq!(out.len(), 2);
    }

    #[test]
    fn downmix_stereo_and_mono() {
        let mut out = vec![5.0];
        downmix_to_mono(&[1.0, 0.0, -1.0, 1.0], 2, &mut out);
        assert_eq!(out, vec![0.5, 0.0]);
        downmix_to_mono(&[0.1, 0.2, 0.3], 1, &mut out);
        assert_eq!(out, vec![0.1, 0.2, 0.3]);
    }

    #[test]
    fn f32_to_i16_saturates() {
        assert_eq!(f32_to_i16(0.0), 0);
        assert_eq!(f32_to_i16(1.0), i16::MAX);
        assert_eq!(f32_to_i16(-1.0), -i16::MAX);
        assert_eq!(f32_to_i16(5.0), i16::MAX);
        assert_eq!(f32_to_i16(-5.0), -i16::MAX);
        assert_eq!(f32_to_i16(f32::INFINITY), i16::MAX);
        assert_eq!(f32_to_i16(f32::NAN), 0);
    }
}
