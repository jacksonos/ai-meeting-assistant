//! Voice activity detection: the `Vad` trait and an energy-based `EnergyVad`.

/// Decides whether a PCM16 frame contains speech.
pub trait Vad: Send {
    fn process(&mut self, frame: &[i16]) -> bool;
    fn reset(&mut self);
}

/// Tuning parameters for [`EnergyVad`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct VadConfig {
    /// Speech threshold above the adaptive noise floor, in dB.
    pub margin_db: f32,
    /// Absolute minimum speech threshold, in dBFS.
    pub min_db: f32,
    /// How long speech stays "on" after the last speech frame, in ms.
    pub hangover_ms: u32,
}

impl Default for VadConfig {
    fn default() -> Self {
        Self {
            margin_db: 9.0,
            min_db: -50.0,
            hangover_ms: 300,
        }
    }
}

/// Initial noise floor estimate, in dBFS.
const INITIAL_FLOOR_DB: f32 = -60.0;
/// Level reported for digital silence, in dBFS.
const SILENCE_DB: f32 = -120.0;
/// Upward adaptation speed of the noise floor outside speech, in dB per second.
const FLOOR_RISE_DB_PER_S: f32 = 6.0;
/// Upward adaptation speed while speech is detected, in dB per second. Slow, so
/// long continuous speech (~15 s) is not absorbed into the floor, but non-zero,
/// so steady noise that starts above the threshold is still learned.
const FLOOR_RISE_SPEECH_DB_PER_S: f32 = 1.0;
/// After `new`/`reset`, the floor follows the level quickly for this long,
/// so the detector does not start by classifying background noise as speech.
const WARMUP_MS: u32 = 500;
/// Fraction of the gap closed per frame upward during warm-up.
const WARMUP_RISE_COEF: f32 = 0.5;
/// Fraction of the gap closed per frame when the level drops below the floor.
const FLOOR_FALL_COEF: f32 = 0.5;

/// Energy-based voice activity detector with adaptive noise floor and hangover.
#[derive(Debug, Clone)]
pub struct EnergyVad {
    frame_ms: u32,
    config: VadConfig,
    noise_floor_db: f32,
    hangover_left_ms: u32,
    warmup_left_ms: u32,
}

impl EnergyVad {
    /// Creates a detector for frames lasting `frame_ms` milliseconds.
    pub fn new(frame_ms: u32) -> Self {
        Self::with_config(frame_ms, VadConfig::default())
    }

    pub fn with_config(frame_ms: u32, config: VadConfig) -> Self {
        Self {
            frame_ms,
            config,
            noise_floor_db: INITIAL_FLOOR_DB,
            hangover_left_ms: 0,
            warmup_left_ms: WARMUP_MS,
        }
    }

    /// Current noise floor estimate in dBFS.
    pub fn noise_floor_db(&self) -> f32 {
        self.noise_floor_db
    }

    fn level_db(frame: &[i16]) -> f32 {
        if frame.is_empty() {
            return SILENCE_DB;
        }
        let sum: f64 = frame
            .iter()
            .map(|&s| {
                let v = f64::from(s) / 32768.0;
                v * v
            })
            .sum();
        let ms = sum / frame.len() as f64;
        if ms <= 1e-12 {
            SILENCE_DB
        } else {
            ((10.0 * ms.log10()) as f32).max(SILENCE_DB)
        }
    }
}

impl Vad for EnergyVad {
    fn process(&mut self, frame: &[i16]) -> bool {
        let level = Self::level_db(frame);
        let threshold = (self.noise_floor_db + self.config.margin_db).max(self.config.min_db);
        let warming_up = self.warmup_left_ms > 0;
        let is_speech = !warming_up && level > threshold;

        if level < self.noise_floor_db {
            self.noise_floor_db += (level - self.noise_floor_db) * FLOOR_FALL_COEF;
        } else if warming_up {
            self.noise_floor_db += (level - self.noise_floor_db) * WARMUP_RISE_COEF;
        } else {
            let rate = if is_speech {
                FLOOR_RISE_SPEECH_DB_PER_S
            } else {
                FLOOR_RISE_DB_PER_S
            };
            let rise = rate * self.frame_ms as f32 / 1000.0;
            self.noise_floor_db = (self.noise_floor_db + rise).min(level);
        }
        self.warmup_left_ms = self.warmup_left_ms.saturating_sub(self.frame_ms);

        if is_speech {
            self.hangover_left_ms = self.config.hangover_ms;
            true
        } else if self.hangover_left_ms > 0 {
            self.hangover_left_ms = self.hangover_left_ms.saturating_sub(self.frame_ms);
            true
        } else {
            false
        }
    }

    fn reset(&mut self) {
        self.noise_floor_db = INITIAL_FLOOR_DB;
        self.hangover_left_ms = 0;
        self.warmup_left_ms = WARMUP_MS;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: usize = 24_000;
    const FRAME_MS: u32 = 20;
    const N: usize = RATE * FRAME_MS as usize / 1000;

    struct Rng(u64);
    impl Rng {
        /// Uniform in [-1, 1).
        fn next(&mut self) -> f32 {
            self.0 = self
                .0
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            ((self.0 >> 40) as f32 / (1u64 << 24) as f32) * 2.0 - 1.0
        }
    }

    fn amp(db: f32) -> f32 {
        32768.0 * 10f32.powf(db / 20.0)
    }

    fn noise_frame(rng: &mut Rng, db: f32) -> Vec<i16> {
        // uniform [-1,1) has RMS 1/sqrt(3)
        let a = amp(db) * 3f32.sqrt();
        (0..N).map(|_| (rng.next() * a) as i16).collect()
    }

    fn tone_frame(rng: &mut Rng, idx: usize, tone_db: f32, noise_db: f32) -> Vec<i16> {
        let a = amp(tone_db) * 2f32.sqrt();
        let na = amp(noise_db) * 3f32.sqrt();
        (0..N)
            .map(|i| {
                let t = (idx * N + i) as f32 / RATE as f32;
                let s = a * (2.0 * std::f32::consts::PI * 440.0 * t).sin() + rng.next() * na;
                s.clamp(-32768.0, 32767.0) as i16
            })
            .collect()
    }

    #[test]
    fn long_continuous_speech_stays_speech() {
        let mut vad = EnergyVad::new(FRAME_MS);
        let mut rng = Rng(7);
        for _ in 0..200 {
            vad.process(&noise_frame(&mut rng, -45.0));
        }
        // 10 s without pauses: the floor must not catch up with the speech level.
        for i in 0..500 {
            assert!(
                vad.process(&tone_frame(&mut rng, i, -20.0, -45.0)),
                "frame {i}"
            );
        }
    }

    #[test]
    fn noise_present_from_the_start_is_learned() {
        let mut vad = EnergyVad::new(FRAME_MS);
        let mut rng = Rng(8);
        // Noise well above the initial floor from the first frame.
        for _ in 0..50 {
            vad.process(&noise_frame(&mut rng, -30.0));
        }
        for _ in 0..200 {
            assert!(!vad.process(&noise_frame(&mut rng, -30.0)));
        }
    }

    #[test]
    fn silence_is_never_speech() {
        let mut vad = EnergyVad::new(FRAME_MS);
        let frame = vec![0i16; N];
        for _ in 0..500 {
            assert!(!vad.process(&frame));
        }
    }

    #[test]
    fn steady_noise_is_not_speech_after_adaptation() {
        let mut vad = EnergyVad::new(FRAME_MS);
        let mut rng = Rng(1);
        for _ in 0..150 {
            vad.process(&noise_frame(&mut rng, -40.0));
        }
        for _ in 0..500 {
            assert!(!vad.process(&noise_frame(&mut rng, -40.0)));
        }
    }

    #[test]
    fn tone_bursts_over_noise_are_speech() {
        let mut vad = EnergyVad::new(FRAME_MS);
        let mut rng = Rng(2);
        for _ in 0..200 {
            vad.process(&noise_frame(&mut rng, -45.0));
        }
        for burst in 0..3 {
            for i in 0..10 {
                assert!(
                    vad.process(&tone_frame(&mut rng, i, -20.0, -45.0)),
                    "burst {burst} frame {i}"
                );
            }
            for _ in 0..40 {
                vad.process(&noise_frame(&mut rng, -45.0));
            }
            assert!(!vad.process(&noise_frame(&mut rng, -45.0)));
        }
    }

    #[test]
    fn hangover_lasts_about_300ms() {
        let mut vad = EnergyVad::new(FRAME_MS);
        let mut rng = Rng(3);
        for _ in 0..200 {
            vad.process(&noise_frame(&mut rng, -45.0));
        }
        for i in 0..10 {
            assert!(vad.process(&tone_frame(&mut rng, i, -20.0, -45.0)));
        }
        let mut true_frames = 0;
        for _ in 0..50 {
            if vad.process(&noise_frame(&mut rng, -45.0)) {
                true_frames += 1;
            } else {
                break;
            }
        }
        let ms = true_frames * FRAME_MS;
        assert!((300..=320).contains(&ms), "hangover {ms} ms");
    }

    #[test]
    fn quiet_tone_below_min_db_is_not_speech() {
        let mut vad = EnergyVad::new(FRAME_MS);
        let mut rng = Rng(4);
        for i in 0..300 {
            let f = tone_frame(&mut rng, i, -55.0, -90.0);
            assert!(!vad.process(&f));
        }
    }

    #[test]
    fn reset_restores_initial_state() {
        let mut vad = EnergyVad::new(FRAME_MS);
        let mut rng = Rng(5);
        for i in 0..10 {
            vad.process(&tone_frame(&mut rng, i, -20.0, -45.0));
        }
        vad.reset();
        assert_eq!(vad.noise_floor_db(), INITIAL_FLOOR_DB);
        assert!(!vad.process(&vec![0i16; N]));
    }
}
