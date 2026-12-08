//! Voice activity detection. `EnergyVad` is implemented in M2 task 4.

/// Decides whether a PCM16 frame contains speech.
pub trait Vad: Send {
    fn process(&mut self, frame: &[i16]) -> bool;
    fn reset(&mut self);
}
