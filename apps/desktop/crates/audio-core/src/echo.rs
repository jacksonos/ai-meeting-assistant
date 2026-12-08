//! Echo detection by envelope correlation between channels (ADR-016).
//!
//! There is no AEC in v1. When the microphone channel contains the system
//! audio (speakers instead of headphones) the log-RMS envelopes of both
//! channels are strongly correlated at a small positive lag. The detector
//! keeps a sliding window of per-frame log-RMS values per channel and
//! computes the max Pearson correlation over lags `0..=max_lag_ms`.

use std::collections::VecDeque;

/// Duration of one frame in milliseconds.
const FRAME_MS: u32 = 20;
/// Envelope floor in dBFS (digital silence maps here).
const FLOOR_DB: f32 = -100.0;
/// Minimum overlapping frames required to correlate (0.5 s).
const MIN_OVERLAP: usize = 25;

/// Tunables for [`EchoDetector`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EchoConfig {
    /// Sliding window length in milliseconds.
    pub window_ms: u32,
    /// Maximum lag (mic behind system) searched, in milliseconds.
    pub max_lag_ms: u32,
    /// Correlation at or above which echo becomes suspected.
    pub threshold: f32,
    /// Once suspected, correlation must drop below this to clear.
    pub release_threshold: f32,
    /// Minimum standard deviation (dB) of the system envelope to count as activity.
    pub min_system_std_db: f32,
    /// Minimum peak level (dBFS) of the system envelope to count as activity.
    pub min_system_peak_db: f32,
}

impl Default for EchoConfig {
    fn default() -> Self {
        Self {
            window_ms: 3000,
            max_lag_ms: 400,
            threshold: 0.6,
            release_threshold: 0.45,
            min_system_std_db: 3.0,
            min_system_peak_db: -60.0,
        }
    }
}

/// Result of [`EchoDetector::evaluate`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EchoEstimate {
    /// Max normalized cross-correlation over lags (0 when undetermined).
    pub correlation: f32,
    /// Lag in ms at which the maximum was found.
    pub lag_ms: u32,
    /// Whether echo is currently suspected (with hysteresis).
    pub suspected: bool,
}

/// Detects the microphone picking up the system audio.
#[derive(Debug, Clone)]
pub struct EchoDetector {
    cfg: EchoConfig,
    system: VecDeque<f32>,
    mic: VecDeque<f32>,
    suspected: bool,
}

impl Default for EchoDetector {
    fn default() -> Self {
        Self::new(EchoConfig::default())
    }
}

fn log_rms(frame: &[i16]) -> f32 {
    if frame.is_empty() {
        return FLOOR_DB;
    }
    let sum: f64 = frame.iter().map(|&s| f64::from(s) * f64::from(s)).sum();
    let rms = (sum / frame.len() as f64).sqrt() / 32768.0;
    ((20.0 * rms.log10()) as f32).max(FLOOR_DB)
}

fn push_bounded(q: &mut VecDeque<f32>, v: f32, cap: usize) {
    if q.len() >= cap {
        q.pop_front();
    }
    q.push_back(v);
}

/// Pearson correlation of `a` and `b` (same length); 0 if degenerate.
fn pearson(a: impl Iterator<Item = f32> + Clone, b: impl Iterator<Item = f32> + Clone) -> f32 {
    let (mut n, mut sa, mut sb) = (0.0f64, 0.0f64, 0.0f64);
    for (x, y) in a.clone().zip(b.clone()) {
        n += 1.0;
        sa += f64::from(x);
        sb += f64::from(y);
    }
    if n < 2.0 {
        return 0.0;
    }
    let (ma, mb) = (sa / n, sb / n);
    let (mut cov, mut va, mut vb) = (0.0f64, 0.0f64, 0.0f64);
    for (x, y) in a.zip(b) {
        let (dx, dy) = (f64::from(x) - ma, f64::from(y) - mb);
        cov += dx * dy;
        va += dx * dx;
        vb += dy * dy;
    }
    if va < 1e-9 || vb < 1e-9 {
        return 0.0;
    }
    (cov / (va.sqrt() * vb.sqrt())) as f32
}

impl EchoDetector {
    /// Creates a detector with the given configuration.
    pub fn new(cfg: EchoConfig) -> Self {
        Self {
            cfg,
            system: VecDeque::new(),
            mic: VecDeque::new(),
            suspected: false,
        }
    }

    fn cap(&self) -> usize {
        ((self.cfg.window_ms / FRAME_MS) as usize).max(MIN_OVERLAP)
    }

    /// Feeds one 20 ms system-audio frame.
    pub fn push_system(&mut self, frame: &[i16]) {
        let cap = self.cap();
        push_bounded(&mut self.system, log_rms(frame), cap);
    }

    /// Feeds one 20 ms microphone frame.
    pub fn push_microphone(&mut self, frame: &[i16]) {
        let cap = self.cap();
        push_bounded(&mut self.mic, log_rms(frame), cap);
    }

    /// Clears all history and the suspected state.
    pub fn reset(&mut self) {
        self.system.clear();
        self.mic.clear();
        self.suspected = false;
    }

    fn system_active(&self) -> bool {
        let n = self.system.len();
        if n < MIN_OVERLAP {
            return false;
        }
        let mean = self.system.iter().sum::<f32>() / n as f32;
        let var = self.system.iter().map(|v| (v - mean).powi(2)).sum::<f32>() / n as f32;
        let peak = self.system.iter().copied().fold(FLOOR_DB, f32::max);
        var.sqrt() >= self.cfg.min_system_std_db && peak >= self.cfg.min_system_peak_db
    }

    /// Computes the current estimate. Call roughly once per second.
    pub fn evaluate(&mut self) -> EchoEstimate {
        let (mut best, mut best_lag) = (0.0f32, 0u32);
        if self.system_active() {
            let max_lag = (self.cfg.max_lag_ms / FRAME_MS) as usize;
            for lag in 0..=max_lag {
                // Aligned from the newest frame: mic[i] vs system[i - lag].
                if self.system.len() <= lag {
                    break;
                }
                let n = self.mic.len().min(self.system.len() - lag);
                if n < MIN_OVERLAP {
                    break;
                }
                let m_start = self.mic.len() - n;
                let s_start = self.system.len() - lag - n;
                let c = pearson(
                    self.mic.iter().skip(m_start).take(n).copied(),
                    self.system.iter().skip(s_start).take(n).copied(),
                );
                if c > best {
                    best = c;
                    best_lag = lag as u32 * FRAME_MS;
                }
            }
            self.suspected = decide(&self.cfg, self.suspected, best);
        } else {
            self.suspected = false;
        }
        EchoEstimate {
            correlation: best,
            lag_ms: best_lag,
            suspected: self.suspected,
        }
    }
}

/// Hysteresis decision given previous state and current correlation.
fn decide(cfg: &EchoConfig, was_suspected: bool, corr: f32) -> bool {
    if was_suspected {
        corr >= cfg.release_threshold
    } else {
        corr >= cfg.threshold
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FRAME: usize = 480;

    struct Rng(u64);
    impl Rng {
        fn next(&mut self) -> u32 {
            self.0 = self
                .0
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            (self.0 >> 33) as u32
        }
        /// Uniform in [-1, 1).
        fn unit(&mut self) -> f32 {
            self.next() as f32 / (1u32 << 30) as f32 - 1.0
        }
    }

    /// Speech-like: noise carrier with random on/off bursts and varying level.
    fn speech(seed: u64, frames: usize) -> Vec<Vec<i16>> {
        let mut rng = Rng(seed);
        let mut out = Vec::with_capacity(frames);
        while out.len() < frames {
            let len = 5 + rng.next() as usize % 20;
            let on = !rng.next().is_multiple_of(4);
            let amp = 2000.0 + (rng.next() % 8000) as f32;
            for _ in 0..len {
                let f = (0..FRAME)
                    .map(|_| if on { (rng.unit() * amp) as i16 } else { 0 })
                    .collect();
                out.push(f);
            }
        }
        out.truncate(frames);
        out
    }

    fn noise_frame(rng: &mut Rng, amp: f32) -> Vec<i16> {
        (0..FRAME).map(|_| (rng.unit() * amp) as i16).collect()
    }

    fn run(sys: &[Vec<i16>], mic: &[Vec<i16>]) -> EchoEstimate {
        let mut d = EchoDetector::default();
        for (s, m) in sys.iter().zip(mic) {
            d.push_system(s);
            d.push_microphone(m);
        }
        d.evaluate()
    }

    #[test]
    fn echo_is_detected_with_lag() {
        let sys = speech(1, 200);
        let mut rng = Rng(99);
        let delay = 6; // 120 ms
        let mic: Vec<Vec<i16>> = (0..sys.len())
            .map(|k| {
                let mut f = noise_frame(&mut rng, 60.0);
                if k >= delay {
                    for (o, &s) in f.iter_mut().zip(&sys[k - delay]) {
                        *o = o.saturating_add((f32::from(s) * 0.178) as i16);
                    }
                }
                f
            })
            .collect();
        let e = run(&sys, &mic);
        assert!(e.suspected, "{e:?}");
        assert!(e.correlation > 0.8, "{e:?}");
        assert!((100..=140).contains(&e.lag_ms), "{e:?}");
    }

    #[test]
    fn independent_speech_not_suspected() {
        let e = run(&speech(1, 200), &speech(777, 200));
        assert!(!e.suspected, "{e:?}");
    }

    #[test]
    fn both_silent_not_suspected() {
        let z = vec![vec![0i16; FRAME]; 200];
        let e = run(&z, &z);
        assert!(!e.suspected);
        assert_eq!(e.correlation, 0.0);
    }

    #[test]
    fn mic_silent_not_suspected() {
        let z = vec![vec![0i16; FRAME]; 200];
        let e = run(&speech(1, 200), &z);
        assert!(!e.suspected, "{e:?}");
    }

    #[test]
    fn system_silent_not_suspected() {
        let z = vec![vec![0i16; FRAME]; 200];
        let e = run(&z, &speech(1, 200));
        assert!(!e.suspected, "{e:?}");
    }

    #[test]
    fn hysteresis_decision() {
        let c = EchoConfig::default();
        assert!(!decide(&c, false, 0.55));
        assert!(decide(&c, false, 0.6));
        assert!(decide(&c, true, 0.5));
        assert!(!decide(&c, true, 0.44));
    }

    #[test]
    fn stays_suspected_then_clears_when_echo_stops() {
        let sys = speech(1, 200);
        let mic = sys.clone();
        let mut d = EchoDetector::default();
        for (s, m) in sys.iter().zip(&mic) {
            d.push_system(s);
            d.push_microphone(m);
        }
        assert!(d.evaluate().suspected);
        // Mic now carries unrelated speech for a full window.
        let sys2 = speech(5, 200);
        let mic2 = speech(6, 200);
        for (s, m) in sys2.iter().zip(&mic2) {
            d.push_system(s);
            d.push_microphone(m);
        }
        assert!(!d.evaluate().suspected);
    }

    #[test]
    fn unpaired_pushes_do_not_panic() {
        let mut d = EchoDetector::default();
        for s in speech(1, 300) {
            d.push_system(&s);
        }
        let e = d.evaluate();
        assert!(!e.suspected);
    }

    #[test]
    fn reset_clears() {
        let sys = speech(1, 200);
        let mut d = EchoDetector::default();
        for s in &sys {
            d.push_system(s);
            d.push_microphone(s);
        }
        assert!(d.evaluate().suspected);
        d.reset();
        let e = d.evaluate();
        assert!(!e.suspected);
        assert_eq!(e.correlation, 0.0);
    }
}
