//! Per-channel pipeline: decode, downmix, resample, frame, VAD, meter, send.
//!
//! Runs on the capture thread. Intermediate buffers are reused, so the only
//! steady-state allocation is the `Box<[i16]>` owned by each emitted frame.
//!
//! # Timestamp approximation
//!
//! `captured_at_ns` passed to `push` is the capture time of the *first* input
//! sample of that buffer. The buffer end is `T + input_duration`. Everything the
//! resampler has emitted so far corresponds to input up to that end minus the
//! resampler delay, so the frame that completes at offset `c` of this buffer's
//! resampled output starts at
//! `T + input_duration - delay - (samples_after_frame_start) / rate`
//! where `samples_after_frame_start = spf + (n - c)` and `n` is the number of
//! resampled samples produced by this buffer. The result is clamped so
//! timestamps never decrease across frames.
//!
//! # Running clock
//!
//! The pipeline keeps `next_ns`, the expected capture time of the next input
//! sample: the last data buffer's `captured_at_ns` plus its input duration,
//! advanced further by every silence chunk. `push` re-anchors the clock with the
//! real timestamp; `push_silence` has no timestamp of its own and starts at the
//! clock. Before any data has arrived the clock starts at 0 (silence-only
//! streams are 0-relative); the first data buffer re-anchors it and the
//! monotonic clamp keeps frame timestamps non-decreasing.

use std::sync::Arc;

use crate::convert::{InputFormat, decode_to_f32, downmix_to_mono};
use crate::framer::Framer;
use crate::meter::ChannelMeter;
use crate::queue::FrameSender;
use crate::resample::Resampler;
use crate::{AudioError, AudioFrame, Channel, OutputFormat, Vad};

/// Callback invoked with every emitted frame before it is sent.
pub type FrameTap = Box<dyn FnMut(&AudioFrame) + Send>;

pub struct ChannelPipeline {
    channel: Channel,
    input: InputFormat,
    output: OutputFormat,
    resampler: Resampler,
    framer: Framer,
    vad: Box<dyn Vad>,
    meter: Arc<ChannelMeter>,
    sender: FrameSender,
    tap: Option<FrameTap>,
    seq: u64,
    discontinuity: bool,
    last_ts: u64,
    next_ns: u64,
    interleaved: Vec<f32>,
    mono: Vec<f32>,
    resampled: Vec<f32>,
}

impl ChannelPipeline {
    pub fn new(
        channel: Channel,
        input: InputFormat,
        output: OutputFormat,
        vad: Box<dyn Vad>,
        meter: Arc<ChannelMeter>,
        sender: FrameSender,
    ) -> Result<Self, AudioError> {
        let spf = output.samples_per_frame();
        if spf == 0 || input.channels == 0 {
            return Err(AudioError::UnsupportedFormat(
                "invalid input/output format".into(),
            ));
        }
        Ok(Self {
            channel,
            input,
            output,
            resampler: Resampler::new(input.sample_rate, output.sample_rate)?,
            framer: Framer::new(spf),
            vad,
            meter,
            sender,
            tap: None,
            seq: 0,
            discontinuity: true,
            last_ts: 0,
            next_ns: 0,
            interleaved: Vec::new(),
            mono: Vec::new(),
            resampled: Vec::new(),
        })
    }

    pub fn input_format(&self) -> &InputFormat {
        &self.input
    }

    /// Sequence number of the next emitted frame.
    pub fn seq(&self) -> u64 {
        self.seq
    }

    /// Continues the sequence at `seq` (used when a pipeline is rebuilt).
    pub fn set_seq(&mut self, seq: u64) {
        self.seq = seq;
    }

    /// Flags the next emitted frame as a discontinuity without resetting state.
    pub fn mark_discontinuity(&mut self) {
        self.discontinuity = true;
    }

    pub fn set_tap(&mut self, tap: FrameTap) {
        self.tap = Some(tap);
    }

    /// Resets resampler, framer and VAD; the next emitted frame is flagged as a
    /// discontinuity. `seq` keeps counting.
    pub fn reset(&mut self) {
        self.resampler.reset();
        self.framer.reset();
        self.vad.reset();
        self.discontinuity = true;
    }

    /// Processes one buffer of interleaved little-endian input samples.
    pub fn push(&mut self, bytes: &[u8], captured_at_ns: u64) {
        decode_to_f32(bytes, &self.input, &mut self.interleaved);
        downmix_to_mono(&self.interleaved, self.input.channels, &mut self.mono);
        self.process_mono(captured_at_ns);
    }

    /// Equivalent to pushing `input_frames` zero-valued input frames, timed
    /// by the running clock (see the module docs).
    pub fn push_silence(&mut self, input_frames: u32) {
        self.mono.clear();
        self.mono.resize(input_frames as usize, 0.0);
        self.process_mono(self.next_ns);
    }

    fn process_mono(&mut self, start_ns: u64) {
        let in_rate = u64::from(self.input.sample_rate.max(1));
        let out_rate = u64::from(self.output.sample_rate.max(1));
        let spf = self.output.samples_per_frame();
        let pending_before = self.framer.pending();
        let in_dur_ns = self.mono.len() as u64 * 1_000_000_000 / in_rate;
        let end_ns = start_ns.saturating_add(in_dur_ns);
        self.next_ns = end_ns;
        let delay_ns = self.resampler.delay() as u64 * 1_000_000_000 / out_rate;

        self.resampled.clear();
        self.resampler.process(&self.mono, &mut self.resampled);
        let n = self.resampled.len();

        let Self {
            channel,
            output,
            framer,
            vad,
            meter,
            sender,
            tap,
            seq,
            discontinuity,
            last_ts,
            resampled,
            ..
        } = self;
        let mut k = 0usize;
        framer.push(resampled, |samples| {
            let end_off = (k + 1) * spf - pending_before;
            k += 1;
            let after = (spf + n - end_off) as u64;
            let back_ns = delay_ns + after * 1_000_000_000 / out_rate;
            let ts = end_ns.saturating_sub(back_ns).max(*last_ts);
            *last_ts = ts;
            let speech = vad.process(samples);
            meter.update(samples, speech);
            let frame = AudioFrame {
                channel: *channel,
                seq: *seq,
                captured_at_ns: ts,
                sample_rate: output.sample_rate,
                samples: samples.into(),
                speech,
                discontinuity: std::mem::take(discontinuity),
            };
            *seq += 1;
            if let Some(t) = tap.as_mut() {
                t(&frame);
            }
            sender.send(frame);
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::convert::SampleKind;
    use crate::queue::{FrameReceiver, frame_queue};
    use crate::vad::EnergyVad;
    use std::sync::Mutex;

    fn make(input: InputFormat, cap: usize) -> (ChannelPipeline, FrameReceiver, Arc<ChannelMeter>) {
        let (tx, rx) = frame_queue(cap);
        let meter = Arc::new(ChannelMeter::new());
        let p = ChannelPipeline::new(
            Channel::System,
            input,
            OutputFormat::default(),
            Box::new(EnergyVad::new(20)),
            Arc::clone(&meter),
            tx,
        )
        .unwrap();
        (p, rx, meter)
    }

    fn f32_stereo() -> InputFormat {
        InputFormat {
            sample_rate: 48_000,
            channels: 2,
            kind: SampleKind::F32,
        }
    }

    fn i16_mono() -> InputFormat {
        InputFormat {
            sample_rate: 24_000,
            channels: 1,
            kind: SampleKind::I16,
        }
    }

    /// Stereo f32 bytes for `n` frames starting at sample index `start`.
    fn stereo_sine(start: usize, n: usize, amp: f32) -> Vec<u8> {
        let mut b = Vec::new();
        for i in start..start + n {
            let s = amp * (2.0 * std::f32::consts::PI * 440.0 * i as f32 / 48_000.0).sin();
            b.extend_from_slice(&s.to_le_bytes());
            b.extend_from_slice(&s.to_le_bytes());
        }
        b
    }

    fn ns(frames: usize, rate: usize) -> u64 {
        (frames * 1_000_000_000 / rate) as u64
    }

    #[test]
    fn resampled_stereo_stream_is_contiguous_and_timed() {
        let (mut p, rx, _m) = make(f32_stereo(), 4096);
        let sizes = [480usize, 441, 1000, 123, 960, 2048, 77, 1500];
        let (mut pos, mut i) = (0usize, 0usize);
        while pos < 96_000 {
            let n = sizes[i % sizes.len()];
            i += 1;
            p.push(&stereo_sine(pos, n, 0.5), ns(pos, 48_000));
            pos += n;
        }
        let frames: Vec<_> = rx.drain().collect();
        assert!(frames.iter().all(|f| f.samples.len() == 480));
        assert!(frames.iter().all(|f| f.sample_rate == 24_000));
        for (i, f) in frames.iter().enumerate() {
            assert_eq!(f.seq, i as u64);
        }
        assert!(
            frames
                .windows(2)
                .all(|w| w[0].captured_at_ns <= w[1].captured_at_ns)
        );
        let expected = (pos / 2).saturating_sub(p.resampler.delay()) / 480;
        assert!((frames.len() as i64 - expected as i64).abs() <= 1);
        assert!(frames[0].discontinuity);
        assert!(frames[1..].iter().all(|f| !f.discontinuity));
    }

    #[test]
    fn i16_passthrough_is_exact() {
        let (mut p, rx, _m) = make(i16_mono(), 64);
        let src: Vec<i16> = (0..960)
            .map(|i| ((i * 37) % 20000 - 10000) as i16)
            .collect();
        let bytes: Vec<u8> = src.iter().flat_map(|s| s.to_le_bytes()).collect();
        p.push(&bytes, 0);
        let out: Vec<i16> = rx.drain().flat_map(|f| f.samples.to_vec()).collect();
        assert_eq!(out.len(), 960);
        assert!(out.iter().zip(&src).all(|(a, b)| (a - b).abs() <= 1));
    }

    #[test]
    fn speech_and_meter() {
        let (mut p, rx, meter) = make(i16_mono(), 4096);
        let mut t = 0usize;
        let mut push = |p: &mut ChannelPipeline, tone: bool, ms: usize| {
            let n = 24 * ms;
            let mut seed = 12345u32;
            let bytes: Vec<u8> = (0..n)
                .flat_map(|i| {
                    seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
                    let noise = ((seed >> 16) as i32 % 40) - 20;
                    let v = if tone {
                        (30000.0
                            * (2.0 * std::f32::consts::PI * 440.0 * (t + i) as f32 / 24000.0).sin())
                            as i32
                    } else {
                        noise
                    };
                    (v as i16).to_le_bytes()
                })
                .collect();
            p.push(&bytes, ns(t, 24_000));
            t += n;
        };
        push(&mut p, false, 1000);
        let quiet: Vec<_> = rx.drain().collect();
        assert!(quiet.iter().all(|f| !f.speech));
        push(&mut p, true, 400);
        let loud: Vec<_> = rx.drain().collect();
        assert!(loud.iter().any(|f| f.speech));
        assert!(meter.snapshot().rms_db > -10.0);
        assert!(meter.snapshot().speech);
    }

    #[test]
    fn silence_is_zero_frames_and_counts_in_timing() {
        let (mut p, rx, _m) = make(f32_stereo(), 64);
        p.push(&stereo_sine(0, 4800, 0.5), 0);
        p.push_silence(48_000);
        p.push(&stereo_sine(52_800, 4800, 0.5), ns(52_800, 48_000));
        let frames: Vec<_> = rx.drain().collect();
        // ~1.2 s of audio at 20 ms frames, minus resampler delay.
        assert!(frames.len() >= 55, "{}", frames.len());
        assert!(
            frames[20..40]
                .iter()
                .all(|f| f.samples.iter().all(|&s| s == 0))
        );
        let last = frames.last().unwrap();
        assert!(last.captured_at_ns >= 1_000_000_000);
    }

    #[test]
    fn silence_keeps_timestamps_monotonic_and_evenly_spaced() {
        let (mut p, rx, _m) = make(f32_stereo(), 4096);
        let t0 = 5_000_000_000u64; // QPC-like large base
        // 100 ms data, 300 ms silence (in 10 ms chunks), 100 ms data.
        for i in 0..10 {
            p.push(&stereo_sine(i * 480, 480, 0.5), t0 + ns(i * 480, 48_000));
        }
        for _ in 0..30 {
            p.push_silence(480);
        }
        for i in 40..50 {
            p.push(&stereo_sine(i * 480, 480, 0.5), t0 + ns(i * 480, 48_000));
        }
        let frames: Vec<_> = rx.drain().collect();
        assert!(frames.len() >= 20, "{}", frames.len());
        for w in frames.windows(2) {
            let d = w[1].captured_at_ns as i64 - w[0].captured_at_ns as i64;
            assert!((d - 20_000_000).abs() <= 1_000_000, "step {d}");
        }
        assert!(frames[0].captured_at_ns >= t0 - 20_000_000);
    }

    #[test]
    fn silence_first_is_zero_relative_then_data_reanchors() {
        let (mut p, rx, _m) = make(f32_stereo(), 64);
        p.push_silence(48_000);
        let f: Vec<_> = rx.drain().collect();
        assert!(f.last().unwrap().captured_at_ns <= 1_000_000_000);
        p.push(&stereo_sine(0, 4800, 0.5), 9_000_000_000);
        p.push(&stereo_sine(4800, 4800, 0.5), 9_100_000_000);
        let f: Vec<_> = rx.drain().collect();
        assert!(f.last().unwrap().captured_at_ns >= 9_000_000_000);
    }

    #[test]
    fn mark_discontinuity_flags_next_frame_only() {
        let (mut p, rx, _m) = make(i16_mono(), 64);
        let bytes = vec![0u8; 480 * 2];
        p.push(&bytes, 0);
        p.mark_discontinuity();
        p.push(&bytes, 20_000_000);
        p.push(&bytes, 40_000_000);
        let d: Vec<bool> = rx.drain().map(|f| f.discontinuity).collect();
        assert_eq!(d, [true, true, false]);
    }

    #[test]
    fn reset_flags_next_frame_only() {
        let (mut p, rx, _m) = make(i16_mono(), 64);
        let bytes = vec![0u8; 960 * 2];
        p.push(&bytes, 0);
        p.reset();
        p.push(&bytes, 40_000_000);
        let f: Vec<_> = rx.drain().collect();
        assert_eq!(f.len(), 4);
        let d: Vec<bool> = f.iter().map(|f| f.discontinuity).collect();
        assert_eq!(d, [true, false, true, false]);
        assert_eq!(f[3].seq, 3);
    }

    #[test]
    fn tap_sees_every_frame() {
        let (mut p, rx, _m) = make(i16_mono(), 64);
        let seen = Arc::new(Mutex::new(Vec::new()));
        let s2 = Arc::clone(&seen);
        p.set_tap(Box::new(move |f| s2.lock().unwrap().push(f.seq)));
        p.push(&vec![0u8; 480 * 2 * 5], 0);
        assert_eq!(*seen.lock().unwrap(), vec![0, 1, 2, 3, 4]);
        assert_eq!(rx.drain().count(), 5);
    }

    #[test]
    fn overflow_drops_without_blocking() {
        let (mut p, rx, _m) = make(i16_mono(), 2);
        p.push(&vec![0u8; 480 * 2 * 10], 0);
        assert_eq!(rx.len(), 2);
        assert_eq!(rx.dropped(), 8);
    }
}
