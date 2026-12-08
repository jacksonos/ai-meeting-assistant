//! Atomic per-channel meter (rms, peak, speech, drops).

use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};

use serde::Serialize;

/// RMS floor reported for silence.
const FLOOR_DB: f32 = -100.0;

/// Point-in-time copy of a channel meter.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MeterSnapshot {
    pub rms_db: f32,
    pub peak: f32,
    pub speech: bool,
    pub drops: u64,
}

/// Lock-free meter shared between the audio thread and readers.
#[derive(Debug)]
pub struct ChannelMeter {
    rms_db: AtomicU32,
    peak: AtomicU32,
    speech: AtomicBool,
    drops: AtomicU64,
}

impl Default for ChannelMeter {
    fn default() -> Self {
        Self::new()
    }
}

impl ChannelMeter {
    pub fn new() -> Self {
        Self {
            rms_db: AtomicU32::new(FLOOR_DB.to_bits()),
            peak: AtomicU32::new(0.0f32.to_bits()),
            speech: AtomicBool::new(false),
            drops: AtomicU64::new(0),
        }
    }

    /// Updates RMS (dBFS, floor -100), peak (0..1) and speech flag.
    pub fn update(&self, samples: &[i16], speech: bool) {
        let mut sum = 0.0f64;
        let mut peak = 0.0f32;
        for &s in samples {
            let v = f32::from(s) / 32768.0;
            sum += f64::from(v) * f64::from(v);
            peak = peak.max(v.abs());
        }
        let rms_db = if samples.is_empty() || sum == 0.0 {
            FLOOR_DB
        } else {
            let rms = (sum / samples.len() as f64).sqrt();
            ((20.0 * rms.log10()) as f32).max(FLOOR_DB)
        };
        self.rms_db.store(rms_db.to_bits(), Ordering::Relaxed);
        self.peak.store(peak.min(1.0).to_bits(), Ordering::Relaxed);
        self.speech.store(speech, Ordering::Relaxed);
    }

    /// Adds `n` to the dropped-frame counter.
    pub fn add_drops(&self, n: u64) {
        self.drops.fetch_add(n, Ordering::Relaxed);
    }

    pub fn snapshot(&self) -> MeterSnapshot {
        MeterSnapshot {
            rms_db: f32::from_bits(self.rms_db.load(Ordering::Relaxed)),
            peak: f32::from_bits(self.peak.load(Ordering::Relaxed)),
            speech: self.speech.load(Ordering::Relaxed),
            drops: self.drops.load(Ordering::Relaxed),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use std::thread;

    fn sine(n: usize) -> Vec<i16> {
        (0..n)
            .map(|i| {
                let p = 2.0 * std::f64::consts::PI * 440.0 * i as f64 / 48_000.0;
                (p.sin() * 32767.0).round() as i16
            })
            .collect()
    }

    #[test]
    fn full_scale_sine_is_minus_3db() {
        let m = ChannelMeter::new();
        m.update(&sine(48_000), true);
        let s = m.snapshot();
        assert!((s.rms_db + 3.01).abs() < 0.1, "{}", s.rms_db);
        assert!((s.peak - 1.0).abs() < 0.01);
        assert!(s.speech);
    }

    #[test]
    fn silence_is_floor() {
        let m = ChannelMeter::new();
        m.update(&[0; 480], false);
        let s = m.snapshot();
        assert_eq!(s.rms_db, -100.0);
        assert_eq!(s.peak, 0.0);
        assert!(!s.speech);
        m.update(&[], false);
        assert_eq!(m.snapshot().rms_db, -100.0);
    }

    #[test]
    fn drops_accumulate_and_serialize() {
        let m = ChannelMeter::new();
        m.add_drops(3);
        m.add_drops(4);
        let s = m.snapshot();
        assert_eq!(s.drops, 7);
        let j = serde_json::to_string(&s).unwrap();
        assert!(j.contains("rmsDb") && j.contains("drops"));
    }

    #[test]
    fn usable_from_two_threads() {
        let m = Arc::new(ChannelMeter::new());
        let m2 = Arc::clone(&m);
        let t = thread::spawn(move || {
            for _ in 0..1000 {
                m2.add_drops(1);
            }
            m2.update(&[1000; 100], true);
        });
        for _ in 0..1000 {
            m.add_drops(1);
        }
        t.join().unwrap();
        assert_eq!(m.snapshot().drops, 2000);
    }
}
