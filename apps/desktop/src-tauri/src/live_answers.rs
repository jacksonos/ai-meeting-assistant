//! Maps Gemini Live model answers to the existing suggestion events (ADR-022).
//!
//! Pure logic only (no Tauri runtime) so it can be unit tested.

use std::collections::HashMap;

use copilot_contracts::{
    CopilotEvent, Suggestion, SuggestionAlternative, SuggestionDelta, SuggestionDepth,
    SuggestionStatus, SuggestionStyle,
};
use copilot_transcription_core::ModelAnswer;

pub const MODEL_ID: &str = "gemini:live";
const LABEL: &str = "Respuesta";

/// Parses the `COPILOT_GEMINI_LIVE` env value (`1` / `true`, case-insensitive).
pub fn parse_flag(value: Option<&str>) -> bool {
    value.is_some_and(|v| {
        let v = v.trim();
        v == "1" || v.eq_ignore_ascii_case("true")
    })
}

/// Accumulates deltas per answer id and produces suggestion events.
#[derive(Default)]
pub struct LiveAnswerMapper {
    buffers: HashMap<String, String>,
}

fn alternative(text: &str) -> SuggestionAlternative {
    SuggestionAlternative {
        rank: std::num::NonZero::new(1).unwrap(),
        label: LABEL.try_into().unwrap(),
        text: text.to_string(),
    }
}

impl LiveAnswerMapper {
    pub fn map(&mut self, answer: &ModelAnswer, now_ms: u64) -> Vec<CopilotEvent> {
        // Contract strings must be non-empty; skip malformed input instead of panicking.
        if answer.id.is_empty() || answer.session_id.is_empty() {
            return Vec::new();
        }
        let question_id = format!("q-live-{}", answer.id);
        let suggestion = |status: SuggestionStatus, alts: Vec<SuggestionAlternative>| Suggestion {
            id: answer.id.as_str().try_into().unwrap(),
            session_id: answer.session_id.as_str().try_into().unwrap(),
            question_id: question_id.as_str().try_into().unwrap(),
            style: SuggestionStyle::Technical,
            depth: SuggestionDepth::Medium,
            model_id: MODEL_ID.try_into().unwrap(),
            status,
            alternatives: alts,
            timestamp: now_ms,
        };

        let mut events = Vec::new();
        if answer.done {
            let Some(text) = self.buffers.remove(&answer.id) else {
                return events;
            };
            events.push(CopilotEvent::SuggestionCompleted(suggestion(
                SuggestionStatus::Completed,
                vec![alternative(&text)],
            )));
            return events;
        }
        if answer.delta.is_empty() {
            return events;
        }
        let is_first = !self.buffers.contains_key(&answer.id);
        let buf = self.buffers.entry(answer.id.clone()).or_default();
        buf.push_str(&answer.delta);
        let text = buf.clone();
        if is_first {
            events.push(CopilotEvent::SuggestionStarted(suggestion(
                SuggestionStatus::Streaming,
                Vec::new(),
            )));
        }
        events.push(CopilotEvent::SuggestionDelta(SuggestionDelta {
            id: answer.id.as_str().try_into().unwrap(),
            session_id: answer.session_id.as_str().try_into().unwrap(),
            question_id: question_id.as_str().try_into().unwrap(),
            delta: answer.delta.clone(),
            text: text.clone(),
            alternatives: vec![alternative(&text)],
        }));
        events
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use copilot_contracts::TranscriptSource;

    fn ans(id: &str, delta: &str, done: bool) -> ModelAnswer {
        ModelAnswer {
            session_id: "s1".into(),
            source: TranscriptSource::System,
            id: id.into(),
            delta: delta.into(),
            done,
        }
    }

    #[test]
    fn parses_env_flag() {
        assert!(parse_flag(Some("1")));
        assert!(parse_flag(Some("TRUE")));
        assert!(!parse_flag(Some("0")));
        assert!(!parse_flag(Some("")));
        assert!(!parse_flag(None));
    }

    #[test]
    fn maps_started_delta_then_completed_with_accumulated_text() {
        let mut m = LiveAnswerMapper::default();
        let first = m.map(&ans("a1", "Hola ", false), 10);
        assert_eq!(first.len(), 2);
        assert!(matches!(first[0], CopilotEvent::SuggestionStarted(_)));
        assert!(matches!(first[1], CopilotEvent::SuggestionDelta(_)));

        let second = m.map(&ans("a1", "mundo", false), 11);
        assert_eq!(second.len(), 1);
        match &second[0] {
            CopilotEvent::SuggestionDelta(d) => {
                assert_eq!(d.delta, "mundo");
                assert_eq!(d.text, "Hola mundo");
            }
            other => panic!("unexpected {other:?}"),
        }

        let done = m.map(&ans("a1", "", true), 12);
        assert_eq!(done.len(), 1);
        match &done[0] {
            CopilotEvent::SuggestionCompleted(s) => {
                assert_eq!(s.alternatives.len(), 1);
                assert_eq!(s.alternatives[0].text, "Hola mundo");
                assert_eq!(s.status, SuggestionStatus::Completed);
            }
            other => panic!("unexpected {other:?}"),
        }
        // Buffer cleared: a later answer with the same id starts again.
        assert!(matches!(
            m.map(&ans("a1", "x", false), 13)[0],
            CopilotEvent::SuggestionStarted(_)
        ));
    }

    #[test]
    fn ignores_done_without_content_and_empty_ids() {
        let mut m = LiveAnswerMapper::default();
        assert!(m.map(&ans("a2", "", true), 1).is_empty());
        assert!(m.map(&ans("", "x", false), 1).is_empty());
    }
}
