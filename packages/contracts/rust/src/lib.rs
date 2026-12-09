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

        let gemini_res_json = serde_json::json!({
            "provider": "gemini",
            "token": "auth_tokens/test_123",
            "expiresAt": 1_700_000_600_000_u64,
            "endpoint": "wss://generativelanguage.googleapis.com/ws/google.ai.generativelanguage.v1beta.GenerativeService.BidiGenerateContentConstrained",
            "model": "gemini-4-live",
            "sampleRate": 24000
        });
        let gemini_res: TranscriptionTokenResponse =
            serde_json::from_value(gemini_res_json.clone()).expect("valid gemini token response");
        assert_eq!(serde_json::to_value(&gemini_res).unwrap(), gemini_res_json);
    }

    #[test]
    fn gateway_models_session_and_usage_round_trip() {
        let models_json = serde_json::json!({
            "models": [
                {
                    "id": "anthropic:claude-sonnet-4-5",
                    "provider": "anthropic",
                    "model": "claude-sonnet-4-5",
                    "profile": "balanced",
                    "available": true
                },
                {
                    "id": "gemini:gemini-3.8-flash",
                    "provider": "gemini",
                    "model": "gemini-3.8-flash",
                    "profile": "ultra_fast",
                    "available": true
                }
            ]
        });
        let models: ModelsResponse =
            serde_json::from_value(models_json.clone()).expect("valid models response");
        assert_eq!(serde_json::to_value(&models).unwrap(), models_json);

        let session_json = serde_json::json!({
            "id": "sess-1",
            "status": "active",
            "startedAt": 1_700_000_000_000_u64,
            "segmentCount": 0
        });
        let session: SessionInfo =
            serde_json::from_value(session_json.clone()).expect("valid session");
        assert_eq!(serde_json::to_value(&session).unwrap(), session_json);

        let usage_json = serde_json::json!({
            "subject": "desktop",
            "transcriptionTokensIssued": 1,
            "llmRequests": 2,
            "inputTokens": 100,
            "outputTokens": 50,
            "estimatedCostUsd": 0.001,
            "latency": {
                "llmTtft": { "count": 2, "p50Ms": 120.0, "p95Ms": 180.0, "maxMs": 180.0 }
            }
        });
        let usage: UsageSummary = serde_json::from_value(usage_json.clone()).expect("valid usage");
        assert_eq!(serde_json::to_value(&usage).unwrap(), usage_json);
    }

    #[test]
    fn question_and_suggestion_events_round_trip() {
        let events = vec![
            serde_json::json!({
                "type": "question.detected",
                "payload": {
                    "id": "q-1",
                    "sessionId": "s-1",
                    "text": "What is the SLA?",
                    "source": "system",
                    "timestamp": 100_u64,
                    "language": "en"
                }
            }),
            serde_json::json!({
                "type": "suggestion.completed",
                "payload": {
                    "id": "sug-1",
                    "sessionId": "s-1",
                    "questionId": "q-1",
                    "style": "executive",
                    "depth": "short",
                    "modelId": "openai:gpt-4o-mini",
                    "status": "completed",
                    "alternatives": [
                        { "rank": 1, "label": "Opción 1", "text": "99.9% uptime SLA." }
                    ],
                    "timestamp": 200_u64
                }
            }),
            serde_json::json!({
                "type": "suggestion.cancelled",
                "payload": {
                    "id": "sug-1",
                    "sessionId": "s-1",
                    "questionId": "q-1"
                }
            }),
        ];
        for json in events {
            let ev: CopilotEvent = serde_json::from_value(json.clone()).expect("valid event");
            assert_eq!(serde_json::to_value(&ev).unwrap(), json);
        }
    }
}
