//! Mapping of WASAPI mix formats to the engine's `InputFormat`.

use copilot_audio_core::AudioError;
use copilot_audio_core::convert::{InputFormat, SampleKind};
use wasapi::{SampleType, WaveFormat};

/// Pure mapping from the fields of a WAVEFORMATEX(TENSIBLE) to an `InputFormat`.
///
/// `valid_bits` is `wValidBitsPerSample` (equal to `bits` for plain WAVEFORMATEX).
pub fn to_input_format(
    sample_rate: u32,
    channels: u16,
    bits: u16,
    valid_bits: u16,
    sample_type: SampleType,
) -> Result<InputFormat, AudioError> {
    if sample_rate == 0 || channels == 0 {
        return Err(AudioError::UnsupportedFormat(format!(
            "{sample_rate} Hz, {channels} channels"
        )));
    }
    let kind = match (sample_type, bits, valid_bits) {
        (SampleType::Float, 32, _) => SampleKind::F32,
        (SampleType::Int, 16, _) => SampleKind::I16,
        (SampleType::Int, 32, 24) => SampleKind::I24In32,
        (SampleType::Int, 32, 32) => SampleKind::I32,
        _ => {
            return Err(AudioError::UnsupportedFormat(format!(
                "{sample_type} {bits} bits ({valid_bits} valid)"
            )));
        }
    };
    Ok(InputFormat {
        sample_rate,
        channels,
        kind,
    })
}

/// Maps a `WaveFormat` returned by `IAudioClient::GetMixFormat`.
pub fn wave_format_to_input(format: &WaveFormat) -> Result<InputFormat, AudioError> {
    let sample_type = format
        .get_subformat()
        .map_err(|e| AudioError::UnsupportedFormat(e.to_string()))?;
    to_input_format(
        format.get_samplespersec(),
        format.get_nchannels(),
        format.get_bitspersample(),
        format.get_validbitspersample(),
        sample_type,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kind(rate: u32, ch: u16, bits: u16, valid: u16, t: SampleType) -> SampleKind {
        to_input_format(rate, ch, bits, valid, t).unwrap().kind
    }

    #[test]
    fn float32_maps_to_f32() {
        let f = to_input_format(48_000, 2, 32, 32, SampleType::Float).unwrap();
        assert_eq!(f.sample_rate, 48_000);
        assert_eq!(f.channels, 2);
        assert_eq!(f.kind, SampleKind::F32);
    }

    #[test]
    fn int_formats_map_by_container_and_valid_bits() {
        assert_eq!(kind(44_100, 1, 16, 16, SampleType::Int), SampleKind::I16);
        assert_eq!(
            kind(48_000, 2, 32, 24, SampleType::Int),
            SampleKind::I24In32
        );
        assert_eq!(kind(48_000, 2, 32, 32, SampleType::Int), SampleKind::I32);
    }

    #[test]
    fn unsupported_layouts_are_rejected() {
        for (bits, valid, t) in [
            (24, 24, SampleType::Int),
            (64, 64, SampleType::Float),
            (32, 20, SampleType::Int),
            (8, 8, SampleType::Int),
        ] {
            assert!(matches!(
                to_input_format(48_000, 2, bits, valid, t),
                Err(AudioError::UnsupportedFormat(_))
            ));
        }
    }

    #[test]
    fn zero_rate_or_channels_is_rejected() {
        assert!(to_input_format(0, 2, 16, 16, SampleType::Int).is_err());
        assert!(to_input_format(48_000, 0, 16, 16, SampleType::Int).is_err());
    }
}
