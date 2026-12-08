//! Contract types generated at compile time from
//! `packages/contracts/schemas/contracts.schema.json` (ADR-013).
//! Do not hand-write contract types here: edit the schema instead.

typify::import_types!(schema = "../schemas/contracts.schema.json");

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn transcript_event_round_trips_through_json() {
        let json = serde_json::json!({
            "type": "transcript.final",
            "payload": {
                "id": "seg-1",
                "sessionId": "s-1",
                "source": "microphone",
                "text": "hola",
                "timestamp": 1_700_000_000_000_u64,
                "status": "final",
                "language": "es"
            }
        });
        let event: CopilotEvent = serde_json::from_value(json.clone()).expect("valid event");
        assert_eq!(serde_json::to_value(&event).unwrap(), json);
    }

    #[test]
    fn rejects_unknown_source() {
        let json = serde_json::json!({
            "id": "seg-1", "sessionId": "s-1", "source": "speaker",
            "text": "", "timestamp": 0, "status": "partial"
        });
        assert!(serde_json::from_value::<TranscriptSegment>(json).is_err());
    }
}
