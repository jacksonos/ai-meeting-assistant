//! Exact framing: accumulates mono f32 samples and emits frames of a fixed
//! number of i16 samples; the remainder carries to the next push.

use crate::convert::f32_to_i16;

/// Accumulates f32 samples and emits exact i16 frames.
pub struct Framer {
    samples_per_frame: usize,
    pending: Vec<i16>,
    frame: Vec<i16>,
}

impl Framer {
    /// # Panics
    /// Panics if `samples_per_frame` is 0.
    pub fn new(samples_per_frame: usize) -> Self {
        assert!(samples_per_frame > 0, "samples_per_frame must be > 0");
        Self {
            samples_per_frame,
            pending: Vec::with_capacity(samples_per_frame),
            frame: Vec::with_capacity(samples_per_frame),
        }
    }

    /// Push samples; `emit` is called once per complete frame.
    pub fn push(&mut self, samples: &[f32], mut emit: impl FnMut(&[i16])) {
        for &s in samples {
            self.pending.push(f32_to_i16(s));
            if self.pending.len() == self.samples_per_frame {
                std::mem::swap(&mut self.pending, &mut self.frame);
                self.pending.clear();
                emit(&self.frame);
            }
        }
    }

    /// Samples buffered toward the next frame.
    pub fn pending(&self) -> usize {
        self.pending.len()
    }

    pub fn reset(&mut self) {
        self.pending.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn emits_exact_frames_and_carries_remainder() {
        let mut f = Framer::new(480);
        let mut sizes = Vec::new();
        f.push(&vec![0.1; 1000], |fr| sizes.push(fr.len()));
        assert_eq!(sizes, vec![480, 480]);
        assert_eq!(f.pending(), 40);
        f.push(&vec![0.1; 440], |fr| sizes.push(fr.len()));
        assert_eq!(sizes.len(), 3);
        assert_eq!(f.pending(), 0);
    }

    #[test]
    fn saturates() {
        let mut f = Framer::new(3);
        let mut got = Vec::new();
        f.push(&[2.0, -2.0, 0.0], |fr| got.extend_from_slice(fr));
        assert_eq!(got, vec![32767, -32767, 0]);
    }

    #[test]
    fn reset_clears_pending() {
        let mut f = Framer::new(10);
        f.push(&[0.0; 4], |_| panic!("no frame"));
        assert_eq!(f.pending(), 4);
        f.reset();
        assert_eq!(f.pending(), 0);
    }
}
