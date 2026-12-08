//! Bounded frame queue that drops the oldest frame when full.
//!
//! The producer (capture thread) must never block, so when the queue is full
//! `send` evicts the oldest queued frame and retries.
//!
//! # Race semantics
//!
//! Eviction uses an internal receiver clone. If the consumer pops a frame
//! concurrently, the producer may still evict one more frame than strictly
//! needed. At most one extra frame is dropped per race; every eviction is
//! counted in the shared drop counter, so `sent = received + dropped` holds.
//!
//! Because the sender holds an internal receiver clone, the channel never
//! reports disconnection: `recv_timeout` only returns `Timeout` and
//! `try_recv` only returns `Empty`.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::Duration;

use crossbeam_channel::{Receiver, Sender, TrySendError};
pub use crossbeam_channel::{RecvTimeoutError, TryRecvError};

use crate::AudioFrame;

/// Creates a bounded drop-oldest queue. A `capacity` of 0 is treated as 1.
pub fn frame_queue(capacity: usize) -> (FrameSender, FrameReceiver) {
    let (tx, rx) = crossbeam_channel::bounded(capacity.max(1));
    let dropped = Arc::new(AtomicU64::new(0));
    let alive = Arc::new(AtomicBool::new(true));
    (
        FrameSender {
            tx,
            evict: rx.clone(),
            dropped: Arc::clone(&dropped),
            alive: Arc::clone(&alive),
        },
        FrameReceiver { rx, dropped, alive },
    )
}

/// Producer side. Cheap to clone; `send` never blocks.
#[derive(Clone)]
pub struct FrameSender {
    tx: Sender<AudioFrame>,
    evict: Receiver<AudioFrame>,
    dropped: Arc<AtomicU64>,
    alive: Arc<AtomicBool>,
}

impl FrameSender {
    /// Enqueues a frame without blocking, evicting the oldest frames if full.
    /// If the receiver was dropped the frame is discarded (not counted).
    pub fn send(&self, frame: AudioFrame) {
        let mut frame = frame;
        loop {
            if !self.alive.load(Ordering::Acquire) {
                return;
            }
            match self.tx.try_send(frame) {
                Ok(()) => return,
                Err(TrySendError::Disconnected(_)) => return,
                Err(TrySendError::Full(f)) => {
                    frame = f;
                    if self.evict.try_recv().is_ok() {
                        self.dropped.fetch_add(1, Ordering::Relaxed);
                    }
                }
            }
        }
    }

    /// Total frames dropped so far.
    pub fn dropped(&self) -> u64 {
        self.dropped.load(Ordering::Relaxed)
    }
}

/// Consumer side.
pub struct FrameReceiver {
    rx: Receiver<AudioFrame>,
    dropped: Arc<AtomicU64>,
    alive: Arc<AtomicBool>,
}

impl Drop for FrameReceiver {
    fn drop(&mut self) {
        self.alive.store(false, Ordering::Release);
    }
}

impl FrameReceiver {
    pub fn recv_timeout(&self, timeout: Duration) -> Result<AudioFrame, RecvTimeoutError> {
        self.rx.recv_timeout(timeout)
    }

    pub fn try_recv(&self) -> Result<AudioFrame, TryRecvError> {
        self.rx.try_recv()
    }

    /// Total frames dropped by the producer side so far.
    pub fn dropped(&self) -> u64 {
        self.dropped.load(Ordering::Relaxed)
    }

    pub fn len(&self) -> usize {
        self.rx.len()
    }

    pub fn is_empty(&self) -> bool {
        self.rx.is_empty()
    }

    /// Iterates over the frames currently queued without blocking.
    pub fn drain(&self) -> impl Iterator<Item = AudioFrame> + '_ {
        std::iter::from_fn(|| self.rx.try_recv().ok())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Channel;
    use std::time::Instant;

    fn frame(seq: u64) -> AudioFrame {
        AudioFrame {
            channel: Channel::Microphone,
            seq,
            captured_at_ns: seq,
            sample_rate: 16_000,
            samples: vec![0i16; 4].into_boxed_slice(),
            speech: false,
            discontinuity: false,
        }
    }

    #[test]
    fn fifo_under_capacity() {
        let (tx, rx) = frame_queue(8);
        for i in 0..5 {
            tx.send(frame(i));
        }
        assert_eq!(rx.len(), 5);
        let seqs: Vec<u64> = rx.drain().map(|f| f.seq).collect();
        assert_eq!(seqs, vec![0, 1, 2, 3, 4]);
        assert_eq!(rx.dropped(), 0);
        assert!(rx.is_empty());
    }

    #[test]
    fn over_capacity_drops_oldest() {
        let (tx, rx) = frame_queue(4);
        for i in 0..10 {
            tx.send(frame(i));
        }
        assert_eq!(rx.dropped(), 6);
        assert_eq!(tx.dropped(), 6);
        let seqs: Vec<u64> = rx.drain().map(|f| f.seq).collect();
        assert_eq!(seqs, vec![6, 7, 8, 9]);
    }

    #[test]
    fn send_on_full_queue_is_fast() {
        let (tx, _rx) = frame_queue(2);
        let start = Instant::now();
        for i in 0..10_000 {
            tx.send(frame(i));
        }
        assert!(start.elapsed() < Duration::from_millis(100));
    }

    #[test]
    fn recv_timeout_times_out_when_empty() {
        let (_tx, rx) = frame_queue(2);
        assert_eq!(
            rx.recv_timeout(Duration::from_millis(5)).unwrap_err(),
            RecvTimeoutError::Timeout
        );
        assert_eq!(rx.try_recv().unwrap_err(), TryRecvError::Empty);
    }

    #[test]
    fn threaded_no_duplicates_and_accounting() {
        const N: u64 = 20_000;
        let (tx, rx) = frame_queue(16);
        let producer = std::thread::spawn(move || {
            for i in 0..N {
                tx.send(frame(i));
            }
        });
        let mut received = 0u64;
        let mut last: Option<u64> = None;
        while let Ok(f) = rx.recv_timeout(Duration::from_millis(200)) {
            if let Some(l) = last {
                assert!(f.seq > l, "seq not strictly increasing");
            }
            last = Some(f.seq);
            received += 1;
        }
        producer.join().unwrap();
        assert_eq!(received + rx.dropped(), N);
    }

    #[test]
    fn send_after_receiver_drop_is_silent() {
        let (tx, rx) = frame_queue(2);
        let tx2 = tx.clone();
        drop(rx);
        let start = Instant::now();
        for i in 0..100 {
            tx.send(frame(i));
            tx2.send(frame(i));
        }
        assert!(start.elapsed() < Duration::from_millis(100));
        assert_eq!(tx.dropped(), 0);
    }
}
