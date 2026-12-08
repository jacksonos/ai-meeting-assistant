//! Converts 20 ms `AudioFrame`s into fixed-size little-endian PCM16 batches.

use copilot_audio_core::AudioFrame;

/// Buffers mono PCM16 samples as little-endian bytes until `target_bytes` is reached.
#[derive(Debug, Clone)]
pub struct AudioBatcher {
    target_bytes: usize,
    buf: Vec<u8>,
}

impl AudioBatcher {
    pub fn new(sample_rate: u32, batch_ms: u32) -> Self {
        let samples = (sample_rate as usize * batch_ms as usize) / 1000;
        let target_bytes = (samples * 2).max(2);
        Self {
            target_bytes,
            buf: Vec::with_capacity(target_bytes * 2),
        }
    }

    /// Appends `frame` and returns any ready batches.
    /// If `frame.discontinuity` is set and prior bytes are buffered, those prior
    /// bytes are flushed first so discontinuity boundaries stay clean.
    pub fn push(&mut self, frame: &AudioFrame) -> Vec<Vec<u8>> {
        let mut ready = Vec::new();
        if frame.discontinuity && !self.buf.is_empty() {
            ready.push(std::mem::take(&mut self.buf));
        }
        for &sample in frame.samples.iter() {
            self.buf.extend_from_slice(&sample.to_le_bytes());
        }
        while self.buf.len() >= self.target_bytes {
            let tail = self.buf.split_off(self.target_bytes);
            ready.push(std::mem::replace(&mut self.buf, tail));
        }
        ready
    }

    /// Flushes any remaining buffered bytes (e.g., before committing/pausing).
    pub fn flush(&mut self) -> Option<Vec<u8>> {
        if self.buf.is_empty() {
            None
        } else {
            Some(std::mem::take(&mut self.buf))
        }
    }

    pub fn clear(&mut self) {
        self.buf.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use copilot_audio_core::Channel;

    fn frame(samples: &[i16], discontinuity: bool) -> AudioFrame {
        AudioFrame {
            channel: Channel::System,
            seq: 1,
            captured_at_ns: 0,
            sample_rate: 24_000,
            samples: samples.to_vec().into_boxed_slice(),
            speech: true,
            discontinuity,
        }
    }

    #[test]
    fn batches_five_20ms_frames_into_4800_bytes() {
        let mut batcher = AudioBatcher::new(24_000, 100);
        let samples = vec![0x1234_i16; 480];
        for _ in 0..4 {
            assert!(batcher.push(&frame(&samples, false)).is_empty());
        }
        let out = batcher.push(&frame(&samples, false));
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].len(), 4800);
        // Little-endian check: 0x1234 -> [0x34, 0x12]
        assert_eq!(&out[0][0..2], &[0x34, 0x12]);
        assert!(batcher.flush().is_none());
    }

    #[test]
    fn discontinuity_flushes_prior_bytes_first() {
        let mut batcher = AudioBatcher::new(24_000, 100);
        assert!(batcher.push(&frame(&[1, 2], false)).is_empty());
        let out = batcher.push(&frame(&[3, 4], true));
        assert_eq!(out.len(), 1);
        assert_eq!(out[0], vec![1, 0, 2, 0]);
        assert_eq!(batcher.flush(), Some(vec![3, 0, 4, 0]));
    }
}
