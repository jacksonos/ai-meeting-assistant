//! Google Gemini Multimodal Live API WebSocket adapter (`BidiGenerateContentConstrained`).

use std::collections::VecDeque;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as BASE64;
use copilot_contracts::{TranscriptionLanguageMode, TranscriptionTokenResponse};
use futures_util::stream::{SplitSink, SplitStream};
use futures_util::{SinkExt, StreamExt};
use serde::Deserialize;
use tokio::net::TcpStream;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream, connect_async};

use crate::TranscriptionError;
use crate::provider::{
    AsrAdapter, AsrAudioSink, AsrConnection, AsrEventStream, AsrRawEvent, BoxFuture, StreamConfig,
};

type WsStream = WebSocketStream<MaybeTlsStream<TcpStream>>;

/// Connects directly to Gemini Live API using an ephemeral `auth_tokens/...` token.
#[derive(Debug, Default)]
pub struct GeminiLiveAdapter {
    live_answers: bool,
}

impl GeminiLiveAdapter {
    pub fn new() -> Self {
        Self::default()
    }

    /// Enables full-duplex mode: the model also produces suggested replies, surfaced as
    /// [`AsrRawEvent::ModelText`]. Model audio is never stored or forwarded.
    pub fn with_live_answers(mut self, live_answers: bool) -> Self {
        self.live_answers = live_answers;
        self
    }
}

/// Response modalities requested in full-duplex mode.
// TEXT-only output support of the Live model is unverified; switch to ["TEXT"] if confirmed.
const LIVE_ANSWER_MODALITIES: [&str; 1] = ["AUDIO"];

fn build_live_answer_instruction(config: &StreamConfig) -> String {
    let mut text = String::from(
        "You are a discreet meeting assistant listening to a conversation. When the other party asks the user a question, answer with ONE short suggested reply the user can say out loud, in the language of the question (Spanish or English). Otherwise output nothing.",
    );
    append_language_and_vocab(&mut text, config);
    text
}

fn build_setup_message(
    model_path: &str,
    config: &StreamConfig,
    live_answers: bool,
) -> serde_json::Value {
    if live_answers {
        serde_json::json!({
            "setup": {
                "model": model_path,
                "generationConfig": {
                    "responseModalities": LIVE_ANSWER_MODALITIES,
                },
                "systemInstruction": {
                    "parts": [{ "text": build_live_answer_instruction(config) }]
                },
                "inputAudioTranscription": {},
                "outputAudioTranscription": {},
            }
        })
    } else {
        serde_json::json!({
            "setup": {
                "model": model_path,
                "generationConfig": {
                    "responseModalities": ["AUDIO"],
                },
                "systemInstruction": {
                    "parts": [{ "text": build_system_instruction(config) }]
                },
                "inputAudioTranscription": {},
            }
        })
    }
}

fn build_system_instruction(config: &StreamConfig) -> String {
    let mut text = String::from(
        "You are a passive meeting transcription listener. Do not speak or generate conversational replies; focus on accurate speech transcription.",
    );
    append_language_and_vocab(&mut text, config);
    text
}

fn append_language_and_vocab(text: &mut String, config: &StreamConfig) {
    match config.language {
        TranscriptionLanguageMode::Es => {
            text.push_str(" Primary spoken language is Spanish (es).");
        }
        TranscriptionLanguageMode::En => {
            text.push_str(" Primary spoken language is English (en).");
        }
        TranscriptionLanguageMode::Auto => {
            text.push_str(" Spoken language may alternate between Spanish (es) and English (en).");
        }
    }
    let vocab = config.vocabulary_prompt.trim();
    if !vocab.is_empty() {
        text.push_str(" Technical vocabulary: ");
        text.push_str(vocab);
    }
}

fn build_ws_url(endpoint: &str, token: &str) -> String {
    let sep = if endpoint.contains('?') { '&' } else { '?' };
    format!("{endpoint}{sep}access_token={token}")
}

impl AsrAdapter for GeminiLiveAdapter {
    fn name(&self) -> &'static str {
        "gemini-live"
    }

    fn connect<'a>(
        &'a self,
        token: &'a TranscriptionTokenResponse,
        config: &'a StreamConfig,
    ) -> BoxFuture<'a, Result<AsrConnection, TranscriptionError>> {
        Box::pin(async move {
            let url = build_ws_url(token.endpoint.as_str(), token.token.as_str());
            let (ws, _resp) = connect_async(url.as_str())
                .await
                .map_err(|e| TranscriptionError::Transport(format!("websocket connect: {e}")))?;

            let (mut write, read) = ws.split();
            let model_path = if token.model.starts_with("models/") {
                token.model.to_string()
            } else {
                format!("models/{}", token.model.as_str())
            };

            let setup = build_setup_message(&model_path, config, self.live_answers);

            write
                .send(Message::Text(setup.to_string().into()))
                .await
                .map_err(|e| TranscriptionError::Transport(format!("websocket setup: {e}")))?;

            Ok(AsrConnection {
                sink: Box::new(GeminiAudioSink {
                    write,
                    sample_rate: config.sample_rate,
                }),
                events: Box::new(GeminiEventStream::new(read, self.live_answers)),
            })
        })
    }
}

struct GeminiAudioSink {
    write: SplitSink<WsStream, Message>,
    sample_rate: u32,
}

impl AsrAudioSink for GeminiAudioSink {
    fn send_audio<'a>(
        &'a mut self,
        pcm16_le: &'a [u8],
    ) -> BoxFuture<'a, Result<(), TranscriptionError>> {
        Box::pin(async move {
            if pcm16_le.is_empty() {
                return Ok(());
            }
            let payload = serde_json::json!({
                "realtimeInput": {
                    "audio": {
                        "mimeType": format!("audio/pcm;rate={}", self.sample_rate),
                        "data": BASE64.encode(pcm16_le),
                    }
                }
            });
            self.write
                .send(Message::Text(payload.to_string().into()))
                .await
                .map_err(|e| TranscriptionError::Transport(format!("websocket send: {e}")))
        })
    }

    fn commit(&mut self) -> BoxFuture<'_, Result<(), TranscriptionError>> {
        Box::pin(async move {
            let payload = serde_json::json!({
                "realtimeInput": {
                    "audioStreamEnd": true,
                }
            });
            self.write
                .send(Message::Text(payload.to_string().into()))
                .await
                .map_err(|e| TranscriptionError::Transport(format!("websocket commit: {e}")))
        })
    }

    fn close(&mut self) -> BoxFuture<'_, Result<(), TranscriptionError>> {
        Box::pin(async move {
            let _ = self.write.close().await;
            Ok(())
        })
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct GeminiServerEnvelope {
    setup_complete: Option<serde_json::Value>,
    go_away: Option<serde_json::Value>,
    error: Option<GeminiErrorPayload>,
    server_content: Option<GeminiServerContent>,
}

#[derive(Debug, Deserialize)]
struct GeminiModelTurn {
    parts: Option<Vec<GeminiPart>>,
}

/// Only `text` is read; `inlineData` (model audio) is intentionally not deserialized.
#[derive(Debug, Deserialize)]
struct GeminiPart {
    text: Option<String>,
}

#[derive(Debug, Deserialize)]
struct GeminiErrorPayload {
    code: Option<i64>,
    message: Option<String>,
    status: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct GeminiServerContent {
    input_transcription: Option<GeminiTranscriptionChunk>,
    interim_input_transcription: Option<GeminiTranscriptionChunk>,
    model_turn: Option<GeminiModelTurn>,
    output_transcription: Option<GeminiTranscriptionChunk>,
    turn_complete: Option<bool>,
    generation_complete: Option<bool>,
    interrupted: Option<bool>,
}

#[derive(Debug, Deserialize)]
struct GeminiTranscriptionChunk {
    text: Option<String>,
    finished: Option<bool>,
}

struct GeminiEventStream {
    read: SplitStream<WsStream>,
    parser: GeminiParser,
}

impl GeminiEventStream {
    fn new(read: SplitStream<WsStream>, live_answers: bool) -> Self {
        Self {
            read,
            parser: GeminiParser::new(live_answers),
        }
    }
}

/// Stateful server-message parser (separate from the socket so it is unit-testable).
struct GeminiParser {
    pending: VecDeque<AsrRawEvent>,
    turn_seq: u64,
    confirmed_text: String,
    emitted_text: String,
    closing: bool,
    live_answers: bool,
    answer_open: bool,
}

impl GeminiParser {
    fn new(live_answers: bool) -> Self {
        Self {
            pending: VecDeque::new(),
            turn_seq: 1,
            confirmed_text: String::new(),
            emitted_text: String::new(),
            closing: false,
            live_answers,
            answer_open: false,
        }
    }

    fn push_model_text(&mut self, text: String) {
        if text.is_empty() {
            return;
        }
        self.answer_open = true;
        self.pending
            .push_back(AsrRawEvent::ModelText { text, done: false });
    }

    fn current_item_id(&self) -> String {
        format!("gemini-turn-{}", self.turn_seq)
    }

    fn flush_pending_completed(&mut self) {
        let source = if !self.confirmed_text.trim().is_empty() {
            self.confirmed_text.as_str()
        } else {
            self.emitted_text.as_str()
        };
        let transcript = source.trim().to_string();
        if !transcript.is_empty() {
            self.pending.push_back(AsrRawEvent::Completed {
                item_id: self.current_item_id(),
                transcript,
                language: None,
            });
            self.turn_seq += 1;
        }
        self.confirmed_text.clear();
        self.emitted_text.clear();
    }

    fn process_message(&mut self, text: &str) -> Result<(), TranscriptionError> {
        let env: GeminiServerEnvelope = serde_json::from_str(text)
            .map_err(|e| TranscriptionError::Protocol(format!("invalid Gemini JSON: {e}")))?;

        if let Some(err) = env.error {
            let status = err.status.unwrap_or_else(|| "GEMINI_ERROR".to_string());
            let code_num = err.code.unwrap_or(500);
            let message = err
                .message
                .unwrap_or_else(|| "Gemini Live reported an error".to_string());
            let retryable = !matches!(code_num, 400 | 401 | 403)
                && !matches!(
                    status.as_str(),
                    "INVALID_ARGUMENT" | "UNAUTHENTICATED" | "PERMISSION_DENIED"
                );
            let code = err.code.map_or(status, |n| n.to_string());
            self.pending.push_back(AsrRawEvent::Error {
                code,
                message,
                retryable,
            });
            return Ok(());
        }

        if env.go_away.is_some() {
            self.flush_pending_completed();
            self.closing = true;
            return Ok(());
        }

        if env.setup_complete.is_some() && env.server_content.is_none() {
            return Ok(());
        }

        let Some(sc) = env.server_content else {
            return Ok(());
        };

        if self.live_answers {
            if let Some(turn) = sc.model_turn {
                for part in turn.parts.unwrap_or_default() {
                    if let Some(t) = part.text {
                        self.push_model_text(t);
                    }
                }
            }
            if let Some(out) = sc.output_transcription
                && let Some(t) = out.text
            {
                self.push_model_text(t);
            }
        }

        if let Some(interim) = sc.interim_input_transcription
            && let Some(raw_text) = interim.text
            && !raw_text.is_empty()
            && raw_text.starts_with(&self.emitted_text)
            && raw_text.len() > self.emitted_text.len()
        {
            let delta = raw_text[self.emitted_text.len()..].to_string();
            self.emitted_text = raw_text;
            self.pending.push_back(AsrRawEvent::Delta {
                item_id: self.current_item_id(),
                delta,
                language: None,
            });
        }

        let mut finished = false;
        if let Some(input) = sc.input_transcription {
            if input.finished == Some(true) {
                finished = true;
            }
            if let Some(raw_text) = input.text
                && !raw_text.is_empty()
            {
                self.confirmed_text.push_str(&raw_text);
                if self.confirmed_text.starts_with(&self.emitted_text) {
                    let delta = self.confirmed_text[self.emitted_text.len()..].to_string();
                    self.emitted_text = self.confirmed_text.clone();
                    if !delta.is_empty() {
                        self.pending.push_back(AsrRawEvent::Delta {
                            item_id: self.current_item_id(),
                            delta,
                            language: None,
                        });
                    }
                } else {
                    self.emitted_text.push_str(&raw_text);
                    self.pending.push_back(AsrRawEvent::Delta {
                        item_id: self.current_item_id(),
                        delta: raw_text,
                        language: None,
                    });
                }
            }
        }

        if finished
            || sc.turn_complete == Some(true)
            || sc.generation_complete == Some(true)
            || sc.interrupted == Some(true)
        {
            self.flush_pending_completed();
        }

        if self.live_answers
            && self.answer_open
            && (sc.turn_complete == Some(true) || sc.generation_complete == Some(true))
        {
            self.answer_open = false;
            self.pending.push_back(AsrRawEvent::ModelText {
                text: String::new(),
                done: true,
            });
        }

        Ok(())
    }
}

impl AsrEventStream for GeminiEventStream {
    fn next_event(&mut self) -> BoxFuture<'_, Result<Option<AsrRawEvent>, TranscriptionError>> {
        Box::pin(async move {
            loop {
                if let Some(ev) = self.parser.pending.pop_front() {
                    return Ok(Some(ev));
                }
                if self.parser.closing {
                    return Ok(None);
                }

                let Some(frame) = self.read.next().await else {
                    self.parser.flush_pending_completed();
                    self.parser.closing = true;
                    return Ok(self.parser.pending.pop_front());
                };

                let msg = frame
                    .map_err(|e| TranscriptionError::Transport(format!("websocket read: {e}")))?;

                match msg {
                    Message::Text(txt) => {
                        self.parser.process_message(&txt)?;
                    }
                    Message::Binary(bytes) => {
                        let txt = std::str::from_utf8(&bytes).map_err(|e| {
                            TranscriptionError::Protocol(format!("invalid UTF-8 binary frame: {e}"))
                        })?;
                        self.parser.process_message(txt)?;
                    }
                    Message::Close(_) => {
                        self.parser.flush_pending_completed();
                        self.parser.closing = true;
                    }
                    Message::Ping(_) | Message::Pong(_) | Message::Frame(_) => {}
                }
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::normalizer::SegmentNormalizer;
    use copilot_audio_core::Channel;
    use copilot_contracts::TranscriptStatus;
    use tokio::net::TcpListener;
    use tokio_tungstenite::accept_hdr_async;
    use tokio_tungstenite::tungstenite::handshake::server::{Request, Response};

    #[tokio::test]
    async fn streams_audio_and_parses_text_and_binary_gemini_events() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();

        let server = tokio::spawn(async move {
            let (stream, _) = listener.accept().await.unwrap();
            let mut query_ok = false;
            let ws = accept_hdr_async(stream, |req: &Request, resp: Response| {
                query_ok = req.uri().query().is_some_and(|q| {
                    q.contains("access_token=auth_tokens%2Fgem_123")
                        || q.contains("access_token=auth_tokens/gem_123")
                });
                Ok(resp)
            })
            .await
            .unwrap();
            assert!(query_ok);

            let (mut write, mut read) = ws.split();

            // 1. Setup frame from client
            let setup = match read.next().await.unwrap().unwrap() {
                Message::Text(t) => serde_json::from_str::<serde_json::Value>(&t).unwrap(),
                other => panic!("unexpected frame: {other:?}"),
            };
            assert_eq!(setup["setup"]["model"], "models/gemini-4-live");
            assert_eq!(
                setup["setup"]["generationConfig"]["responseModalities"][0],
                "AUDIO"
            );
            assert_eq!(
                setup["setup"]["inputAudioTranscription"],
                serde_json::json!({})
            );
            let sys_text = setup["setup"]["systemInstruction"]["parts"][0]["text"]
                .as_str()
                .unwrap();
            assert!(sys_text.contains("Fastify, WASAPI"));

            write
                .send(Message::Text(r#"{"setupComplete":{}}"#.into()))
                .await
                .unwrap();

            // 2. Audio + commit from client
            let audio_msg = match read.next().await.unwrap().unwrap() {
                Message::Text(t) => serde_json::from_str::<serde_json::Value>(&t).unwrap(),
                other => panic!("unexpected frame: {other:?}"),
            };
            assert_eq!(
                audio_msg["realtimeInput"]["audio"]["mimeType"],
                "audio/pcm;rate=24000"
            );
            let decoded = BASE64
                .decode(
                    audio_msg["realtimeInput"]["audio"]["data"]
                        .as_str()
                        .unwrap(),
                )
                .unwrap();
            assert_eq!(decoded, vec![10, 20, 30, 40]);

            let commit_msg = match read.next().await.unwrap().unwrap() {
                Message::Text(t) => serde_json::from_str::<serde_json::Value>(&t).unwrap(),
                other => panic!("unexpected frame: {other:?}"),
            };
            assert_eq!(commit_msg["realtimeInput"]["audioStreamEnd"], true);

            // 3. Interim (Text), confirmed chunk (Binary UTF-8), and turnComplete
            write
                .send(Message::Text(
                    r#"{"serverContent":{"interimInputTranscription":{"text":"Hola "}}}"#.into(),
                ))
                .await
                .unwrap();
            write
                .send(Message::Binary(
                    br#"{"serverContent":{"inputTranscription":{"text":"Hola mundo","finished":false}}}"#
                        .to_vec()
                        .into(),
                ))
                .await
                .unwrap();
            write
                .send(Message::Text(
                    r#"{"serverContent":{"turnComplete":true}}"#.into(),
                ))
                .await
                .unwrap();
            let _ = write.close().await;
        });

        let token = TranscriptionTokenResponse {
            provider: "gemini".try_into().unwrap(),
            token: "auth_tokens/gem_123".try_into().unwrap(),
            expires_at: 2_000_000_000,
            endpoint: format!("ws://{addr}/ws").try_into().unwrap(),
            model: "gemini-4-live".try_into().unwrap(),
            sample_rate: 24_000,
        };
        let cfg = StreamConfig {
            channel: Channel::Microphone,
            language: TranscriptionLanguageMode::Auto,
            vocabulary_prompt: "Fastify, WASAPI".to_string(),
            sample_rate: 24_000,
        };

        let adapter = GeminiLiveAdapter::new();
        let mut conn = adapter.connect(&token, &cfg).await.unwrap();
        conn.sink.send_audio(&[10, 20, 30, 40]).await.unwrap();
        conn.sink.commit().await.unwrap();

        let mut normalizer = SegmentNormalizer::new();
        let mut segments = Vec::new();
        while let Some(ev) = conn.events.next_event().await.unwrap() {
            if let Some(seg) = normalizer.apply("sess-g", Channel::Microphone, ev, 100) {
                segments.push(seg);
            }
        }
        conn.sink.close().await.unwrap();
        server.await.unwrap();

        assert_eq!(segments.len(), 3);
        assert_eq!(segments[0].text, "Hola ");
        assert_eq!(segments[0].status, TranscriptStatus::Partial);
        assert_eq!(segments[1].text, "Hola mundo");
        assert_eq!(segments[1].status, TranscriptStatus::Partial);
        assert_eq!(segments[2].text, "Hola mundo");
        assert_eq!(segments[2].status, TranscriptStatus::Final);
        assert_eq!(segments[0].id, segments[2].id);
    }

    fn test_cfg() -> StreamConfig {
        StreamConfig {
            channel: Channel::System,
            language: TranscriptionLanguageMode::Es,
            vocabulary_prompt: "Fastify".to_string(),
            sample_rate: 24_000,
        }
    }

    fn drain(p: &mut GeminiParser) -> Vec<AsrRawEvent> {
        p.pending.drain(..).collect()
    }

    const ANSWER_FRAMES: [&str; 4] = [
        r#"{"serverContent":{"modelTurn":{"parts":[{"text":"Di que "},{"inlineData":{"mimeType":"audio/pcm;rate=24000","data":"AAAA"}}]}}}"#,
        r#"{"serverContent":{"outputTranscription":{"text":"si"}}}"#,
        r#"{"serverContent":{"modelTurn":{"parts":[{"inlineData":{"mimeType":"audio/pcm","data":"BBBB"}}]}}}"#,
        r#"{"serverContent":{"generationComplete":true}}"#,
    ];

    #[test]
    fn setup_message_unchanged_when_live_answers_off_and_extended_when_on() {
        let cfg = test_cfg();
        let off = build_setup_message("models/m", &cfg, false);
        let expected_off = serde_json::json!({
            "setup": {
                "model": "models/m",
                "generationConfig": { "responseModalities": ["AUDIO"] },
                "systemInstruction": { "parts": [{ "text": build_system_instruction(&cfg) }] },
                "inputAudioTranscription": {},
            }
        });
        assert_eq!(off.to_string(), expected_off.to_string());
        assert!(off["setup"].get("outputAudioTranscription").is_none());

        let on = build_setup_message("models/m", &cfg, true);
        assert_eq!(on["setup"]["model"], "models/m");
        assert_eq!(
            on["setup"]["generationConfig"]["responseModalities"],
            serde_json::json!(["AUDIO"])
        );
        assert_eq!(
            on["setup"]["inputAudioTranscription"],
            serde_json::json!({})
        );
        assert_eq!(
            on["setup"]["outputAudioTranscription"],
            serde_json::json!({})
        );
        let text = on["setup"]["systemInstruction"]["parts"][0]["text"]
            .as_str()
            .unwrap();
        assert_ne!(text, build_system_instruction(&cfg));
        assert!(text.contains("ONE short suggested reply"));
        assert!(text.contains("Spanish (es)"));
    }

    #[test]
    fn live_answers_emit_model_text_deltas_then_done_and_ignore_audio() {
        let mut p = GeminiParser::new(true);
        for f in ANSWER_FRAMES {
            p.process_message(f).unwrap();
        }
        assert_eq!(
            drain(&mut p),
            vec![
                AsrRawEvent::ModelText {
                    text: "Di que ".into(),
                    done: false
                },
                AsrRawEvent::ModelText {
                    text: "si".into(),
                    done: false
                },
                AsrRawEvent::ModelText {
                    text: String::new(),
                    done: true
                },
            ]
        );

        // A following turnComplete must not emit a second done.
        p.process_message(r#"{"serverContent":{"turnComplete":true}}"#)
            .unwrap();
        assert!(drain(&mut p).is_empty());
    }

    #[test]
    fn audio_only_model_turn_produces_no_events() {
        let mut p = GeminiParser::new(true);
        p.process_message(ANSWER_FRAMES[2]).unwrap();
        p.process_message(r#"{"serverContent":{"turnComplete":true}}"#)
            .unwrap();
        assert!(drain(&mut p).is_empty());
    }

    #[test]
    fn model_frames_ignored_when_live_answers_off() {
        let mut p = GeminiParser::new(false);
        for f in ANSWER_FRAMES {
            p.process_message(f).unwrap();
        }
        assert!(
            drain(&mut p)
                .iter()
                .all(|e| !matches!(e, AsrRawEvent::ModelText { .. }))
        );
    }

    #[tokio::test]
    async fn handles_go_away_and_non_retryable_errors() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();

        let server = tokio::spawn(async move {
            let (stream, _) = listener.accept().await.unwrap();
            let ws = tokio_tungstenite::accept_async(stream).await.unwrap();
            let (mut write, mut read) = ws.split();
            let _ = read.next().await;

            write
                .send(Message::Text(
                    r#"{"error":{"code":401,"message":"Invalid token","status":"UNAUTHENTICATED"}}"#
                        .into(),
                ))
                .await
                .unwrap();
            write
                .send(Message::Text(
                    r#"{"serverContent":{"inputTranscription":{"text":"Texto parcial"}}}"#.into(),
                ))
                .await
                .unwrap();
            write
                .send(Message::Text(r#"{"goAway":{"timeLeft":"1s"}}"#.into()))
                .await
                .unwrap();
        });

        let token = TranscriptionTokenResponse {
            provider: "gemini".try_into().unwrap(),
            token: "auth_tokens/bad".try_into().unwrap(),
            expires_at: 2_000_000_000,
            endpoint: format!("ws://{addr}/ws").try_into().unwrap(),
            model: "models/gemini-4-live".try_into().unwrap(),
            sample_rate: 24_000,
        };
        let cfg = StreamConfig {
            channel: Channel::System,
            language: TranscriptionLanguageMode::Es,
            vocabulary_prompt: String::new(),
            sample_rate: 24_000,
        };

        let mut conn = GeminiLiveAdapter::new()
            .connect(&token, &cfg)
            .await
            .unwrap();
        let ev1 = conn.events.next_event().await.unwrap().unwrap();
        assert_eq!(
            ev1,
            AsrRawEvent::Error {
                code: "401".to_string(),
                message: "Invalid token".to_string(),
                retryable: false,
            }
        );

        let ev2 = conn.events.next_event().await.unwrap().unwrap();
        assert!(matches!(ev2, AsrRawEvent::Delta { delta, .. } if delta == "Texto parcial"));

        let ev3 = conn.events.next_event().await.unwrap().unwrap();
        assert!(matches!(
            ev3,
            AsrRawEvent::Completed { transcript, .. } if transcript == "Texto parcial"
        ));

        assert!(conn.events.next_event().await.unwrap().is_none());
        server.await.unwrap();
    }
}
