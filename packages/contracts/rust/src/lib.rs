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

    #[test]
    fn transcription_token_contracts_round_trip() {
        let req_json = serde_json::json!({
            "sessionId": "sess-1",
            "channel": "system",
            "language": "auto",
            "prompt": "Fastify, WASAPI"
        });
        let req: TranscriptionTokenRequest =
            serde_json::from_value(req_json.clone()).expect("valid token request");
        assert_eq!(serde_json::to_value(&req).unwrap(), req_json);

        let res_json = serde_json::json!({
            "provider": "openai",
            "token": "ek_123",
            "expiresAt": 1_700_000_600_000_u64,
            "endpoint": "wss://api.openai.com/v1/realtime?intent=transcription",
            "model": "gpt-4o-transcribe",
            "sampleRate": 24000
        });
        let res: TranscriptionTokenResponse =
            serde_json::from_value(res_json.clone()).expect("valid token response");
        assert_eq!(serde_json::to_value(&res).unwrap(), res_json);
    }
}
