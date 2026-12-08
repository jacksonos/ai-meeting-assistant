//! Mono resampling with rubato's FFT resampler (fixed input chunk of 10 ms),
//! skipped when input and output rates already match.
//!
//! The FFT resampler is synchronous and fixed-ratio. It introduces a constant
//! delay of `output_delay()` output samples (half its internal FFT block); the
//! initial output is that much leading silence/ramp-up and is not trimmed.

use rubato::audioadapter_buffers::direct::InterleavedSlice;
use rubato::{Fft, FixedSync, Resampler as _};

use crate::AudioError;

struct FftState {
    rs: Fft<f32>,
    chunk_in: usize,
    /// Pending input, always shorter than `chunk_in` between calls.
    pending: Vec<f32>,
    out_buf: Vec<f32>,
}

/// Mono f32 resampler. Accepts arbitrary input lengths.
pub struct Resampler {
    inner: Option<FftState>,
}

impl Resampler {
    pub fn new(input_rate: u32, output_rate: u32) -> Result<Self, AudioError> {
        if input_rate == 0 || output_rate == 0 {
            return Err(AudioError::UnsupportedFormat(format!(
                "invalid sample rate {input_rate} -> {output_rate}"
            )));
        }
        if input_rate == output_rate {
            return Ok(Self { inner: None });
        }
        let chunk_in = (input_rate as usize / 100).max(1);
        let rs = Fft::<f32>::new(
            input_rate as usize,
            output_rate as usize,
            chunk_in,
            1,
            FixedSync::Input,
        )
        .map_err(|e| AudioError::UnsupportedFormat(format!("resampler: {e}")))?;
        let out_buf = vec![0.0; rs.output_frames_max()];
        Ok(Self {
            inner: Some(FftState {
                rs,
                chunk_in,
                pending: Vec::with_capacity(chunk_in * 2),
                out_buf,
            }),
        })
    }

    /// Fixed delay introduced by the resampler, in output samples (0 on passthrough).
    pub fn delay(&self) -> usize {
        self.inner.as_ref().map_or(0, |s| s.rs.output_delay())
    }

    /// Resample `input`, appending produced samples to `out`.
    pub fn process(&mut self, input: &[f32], out: &mut Vec<f32>) {
        let Some(st) = self.inner.as_mut() else {
            out.extend_from_slice(input);
            return;
        };
        let mut input = input;
        while !input.is_empty() || st.pending.len() >= st.chunk_in {
            if st.pending.len() < st.chunk_in {
                let take = (st.chunk_in - st.pending.len()).min(input.len());
                st.pending.extend_from_slice(&input[..take]);
                input = &input[take..];
                if st.pending.len() < st.chunk_in {
                    break;
                }
            }
            let frames_out = st.out_buf.len();
            let (Ok(inb), Ok(mut outb)) = (
                InterleavedSlice::new(&st.pending[..st.chunk_in], 1, st.chunk_in),
                InterleavedSlice::new_mut(&mut st.out_buf, 1, frames_out),
            ) else {
                st.pending.clear();
                return;
            };
            if let Ok((_, n_out)) = st.rs.process_into_buffer(&inb, &mut outb, None) {
                out.extend_from_slice(&st.out_buf[..n_out]);
            }
            st.pending.clear();
        }
    }

    /// Clear internal buffers and filter state.
    pub fn reset(&mut self) {
        if let Some(st) = self.inner.as_mut() {
            st.pending.clear();
            st.rs.reset();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sine(freq: f32, rate: u32, n: usize) -> Vec<f32> {
        (0..n)
            .map(|i| (2.0 * std::f32::consts::PI * freq * i as f32 / rate as f32).sin() * 0.5)
            .collect()
    }

    fn goertzel(x: &[f32], freq: f32, rate: u32) -> f32 {
        let w = 2.0 * std::f32::consts::PI * freq / rate as f32;
        let c = 2.0 * w.cos();
        let (mut s1, mut s2) = (0.0f32, 0.0f32);
        for &v in x {
            let s = v + c * s1 - s2;
            s2 = s1;
            s1 = s;
        }
        s1 * s1 + s2 * s2 - c * s1 * s2
    }

    fn run_all(rin: u32, rout: u32, input: &[f32]) -> Vec<f32> {
        let mut r = Resampler::new(rin, rout).unwrap();
        let mut out = Vec::new();
        r.process(input, &mut out);
        out
    }

    #[test]
    fn output_length_matches_ratio() {
        for rin in [48_000u32, 44_100, 16_000] {
            let n = rin as usize; // 1 s
            let out = run_all(rin, 24_000, &sine(440.0, rin, n));
            // Whole chunks only: at most one 10 ms input chunk (240 out) is held back.
            let expected = 24_000usize;
            assert!(
                out.len() <= expected && out.len() + 480 >= expected,
                "{rin}: got {}",
                out.len()
            );
        }
    }

    #[test]
    fn sine_energy_stays_at_1khz() {
        let out = run_all(48_000, 24_000, &sine(1000.0, 48_000, 48_000));
        let tail = &out[out.len() / 2..];
        let p1 = goertzel(tail, 1000.0, 24_000);
        let p3 = goertzel(tail, 3000.0, 24_000);
        assert!(p1 > 100.0 * p3, "p1={p1} p3={p3}");
    }

    #[test]
    fn passthrough_when_rates_equal() {
        let input = sine(500.0, 24_000, 1000);
        let out = run_all(24_000, 24_000, &input);
        assert_eq!(out, input);
        assert_eq!(Resampler::new(24_000, 24_000).unwrap().delay(), 0);
    }

    #[test]
    fn zero_rate_is_error() {
        assert!(Resampler::new(0, 24_000).is_err());
    }

    #[test]
    fn reset_clears_state() {
        let input = sine(1000.0, 48_000, 4800);
        let mut r = Resampler::new(48_000, 24_000).unwrap();
        let mut first = Vec::new();
        r.process(&input, &mut first);
        // Leave a partial chunk pending, then reset.
        r.process(&input[..100], &mut Vec::new());
        r.reset();
        let mut second = Vec::new();
        r.process(&input, &mut second);
        assert_eq!(first, second);
    }

    #[test]
    fn arbitrary_chunk_sizes_match_single_push() {
        let input = sine(700.0, 44_100, 44_100);
        let whole = run_all(44_100, 24_000, &input);
        for size in [7usize, 333, 1000] {
            let mut r = Resampler::new(44_100, 24_000).unwrap();
            let mut out = Vec::new();
            for c in input.chunks(size) {
                r.process(c, &mut out);
            }
            assert!(out.len().abs_diff(whole.len()) <= 240, "size {size}");
            let n = out.len().min(whole.len());
            for i in 0..n {
                assert!((out[i] - whole[i]).abs() < 1e-4, "size {size} idx {i}");
            }
        }
    }
}
