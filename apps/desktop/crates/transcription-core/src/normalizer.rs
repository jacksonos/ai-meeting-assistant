//! Normalizes raw ASR partial/final events into `TranscriptSegment`s.
//!
//! Partial and final events for the same turn share a single stable `id` and
//! initial `timestamp` so the UI updates segments in place without duplicates.

use std::collections::HashMap;

use copilot_audio_core::Channel;
use copilot_contracts::{TranscriptSegment, TranscriptSource, TranscriptStatus};

use crate::provider::AsrRawEvent;

#[derive(Debug, Clone)]
struct ActiveSegment {
    id: String,
    text: String,
    timestamp: u64,
    language: Option<String>,
}

fn to_source(channel: Channel) -> TranscriptSource {
    match channel {
        Channel::System => TranscriptSource::System,
        Channel::Microphone => TranscriptSource::Microphone,
    }
}

fn channel_prefix(channel: Channel) -> &'static str {
    match channel {
        Channel::System => "system",
        Channel::Microphone => "microphone",
    }
}

/// Per-channel normalizer mapping provider `item_id`s to [`TranscriptSegment`]s.
#[derive(Debug, Default)]
pub struct SegmentNormalizer {
    active: HashMap<String, ActiveSegment>,
}

impl SegmentNormalizer {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn reset(&mut self) {
        self.active.clear();
    }

    pub fn apply(
        &mut self,
        session_id: &str,
        channel: Channel,
        event: AsrRawEvent,
        now_ms: u64,
    ) -> Option<TranscriptSegment> {
        let prefix = channel_prefix(channel);
        match event {
            AsrRawEvent::Delta {
                item_id,
                delta,
                language,
            } => {
                if delta.is_empty() {
                    return None;
                }
                let id = format!("{prefix}:{item_id}");
                let entry = self
                    .active
                    .entry(id.clone())
                    .or_insert_with(|| ActiveSegment {
                        id: id.clone(),
                        text: String::new(),
                        timestamp: now_ms,
                        language: language.clone(),
                    });
                entry.text.push_str(&delta);
                if language.is_some() {
                    entry.language = language;
                }
                Some(TranscriptSegment {
                    id: entry.id.as_str().try_into().expect("non-empty segment id"),
                    session_id: session_id.try_into().expect("non-empty session_id"),
                    source: to_source(channel),
                    text: entry.text.clone(),
                    timestamp: entry.timestamp,
                    status: TranscriptStatus::Partial,
                    language: entry.language.clone(),
                })
            }
            AsrRawEvent::Completed {
                item_id,
                transcript,
                language,
            } => {
                let id = format!("{prefix}:{item_id}");
                let prev = self.active.remove(&id);
                let trimmed = transcript.trim();
                if trimmed.is_empty() {
                    return None;
                }
                let timestamp = prev.as_ref().map_or(now_ms, |p| p.timestamp);
                let resolved_lang = language.or_else(|| prev.and_then(|p| p.language));
                Some(TranscriptSegment {
                    id: id.as_str().try_into().expect("non-empty segment id"),
                    session_id: session_id.try_into().expect("non-empty session_id"),
                    source: to_source(channel),
                    text: trimmed.to_string(),
                    timestamp,
                    status: TranscriptStatus::Final,
                    language: resolved_lang,
                })
            }
            AsrRawEvent::SpeechStarted
            | AsrRawEvent::SpeechStopped
            | AsrRawEvent::ModelText { .. }
            | AsrRawEvent::Error { .. } => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn partial_and_final_share_id_and_initial_timestamp() {
        let mut norm = SegmentNormalizer::new();
        let d1 = norm
            .apply(
                "sess-1",
                Channel::System,
                AsrRawEvent::Delta {
                    item_id: "item_1".into(),
                    delta: "Hola ".into(),
                    language: Some("es".into()),
                },
                1000,
            )
            .unwrap();
        assert_eq!(&*d1.id, "system:item_1");
        assert_eq!(d1.status, TranscriptStatus::Partial);
        assert_eq!(d1.text, "Hola ");
        assert_eq!(d1.timestamp, 1000);

        let d2 = norm
            .apply(
                "sess-1",
                Channel::System,
                AsrRawEvent::Delta {
                    item_id: "item_1".into(),
                    delta: "team".into(),
                    language: None,
                },
                1150,
            )
            .unwrap();
        assert_eq!(&*d2.id, "system:item_1");
        assert_eq!(d2.text, "Hola team");
        assert_eq!(d2.timestamp, 1000);
        assert_eq!(d2.language.as_deref(), Some("es"));

        let fin = norm
            .apply(
                "sess-1",
                Channel::System,
                AsrRawEvent::Completed {
                    item_id: "item_1".into(),
                    transcript: "  Hola team, how are you?  ".into(),
                    language: Some("en".into()),
                },
                1400,
            )
            .unwrap();
        assert_eq!(&*fin.id, "system:item_1");
        assert_eq!(fin.status, TranscriptStatus::Final);
        assert_eq!(fin.text, "Hola team, how are you?");
        assert_eq!(fin.timestamp, 1000);
        assert_eq!(fin.language.as_deref(), Some("en"));
    }

    #[test]
    fn system_and_microphone_items_never_collide() {
        let mut norm = SegmentNormalizer::new();
        let sys = norm
            .apply(
                "s",
                Channel::System,
                AsrRawEvent::Completed {
                    item_id: "item_1".into(),
                    transcript: "remote".into(),
                    language: None,
                },
                10,
            )
            .unwrap();
        let mic = norm
            .apply(
                "s",
                Channel::Microphone,
                AsrRawEvent::Completed {
                    item_id: "item_1".into(),
                    transcript: "local".into(),
                    language: None,
                },
                20,
            )
            .unwrap();
        assert_ne!(sys.id, mic.id);
        assert_eq!(sys.source, TranscriptSource::System);
        assert_eq!(mic.source, TranscriptSource::Microphone);
    }

    #[test]
    fn empty_completed_transcript_is_skipped() {
        let mut norm = SegmentNormalizer::new();
        assert!(
            norm.apply(
                "s",
                Channel::Microphone,
                AsrRawEvent::Completed {
                    item_id: "item_x".into(),
                    transcript: "   ".into(),
                    language: None,
                },
                10,
            )
            .is_none()
        );
    }
}
