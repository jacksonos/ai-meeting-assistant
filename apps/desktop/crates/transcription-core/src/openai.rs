//! OpenAI Realtime Transcription WebSocket adapter (ADR-012, ADR-017).

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as BASE64;
use copilot_contracts::TranscriptionTokenResponse;
use futures_util::stream::{SplitSink, SplitStream};
use futures_util::{SinkExt, StreamExt};
use serde::Deserialize;
use tokio::net::TcpStream;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream, connect_async};

use crate::TranscriptionError;
use crate::provider::{
    AsrAdapter, AsrAudioSink, AsrConnection, AsrEventStream, AsrRawEvent, BoxFuture, StreamConfig,
};

type WsStream = WebSocketStream<MaybeTlsStream<TcpStream>>;

/// Connects directly to OpenAI Realtime Transcription using an ephemeral token.
#[derive(Debug, Default)]
pub struct OpenAiRealtimeAdapter;

impl OpenAiRealtimeAdapter {
    pub fn new() -> Self {
        Self
    }
}

impl AsrAdapter for OpenAiRealtimeAdapter {
    fn name(&self) -> &'static str {
        "openai-realtime"
    }

    fn connect<'a>(
        &'a self,
        token: &'a TranscriptionTokenResponse,
        _config: &'a StreamConfig,
    ) -> BoxFuture<'a, Result<AsrConnection, TranscriptionError>> {
        Box::pin(async move {
            let mut req = token.endpoint.as_str().into_client_request().map_err(|e| {
                TranscriptionError::Config(format!("invalid realtime endpoint: {e}"))
            })?;
            let auth_value = format!("Bearer {}", *token.token).parse().map_err(|e| {
                TranscriptionError::Config(format!("invalid ephemeral token header: {e}"))
            })?;
            req.headers_mut().insert("Authorization", auth_value);

            let (ws, _resp) = connect_async(req)
                .await
                .map_err(|e| TranscriptionError::Transport(format!("websocket connect: {e}")))?;
            let (write, read) = ws.split();
            Ok(AsrConnection {
                sink: Box::new(OpenAiAudioSink { write }),
                events: Box::new(OpenAiEventStream { read }),
            })
        })
    }
}

struct OpenAiAudioSink {
    write: SplitSink<WsStream, Message>,
}

impl AsrAudioSink for OpenAiAudioSink {
    fn send_audio<'a>(
        &'a mut self,
        pcm16_le: &'a [u8],
    ) -> BoxFuture<'a, Result<(), TranscriptionError>> {
        Box::pin(async move {
            if pcm16_le.is_empty() {
                return Ok(());
            }
            let payload = serde_json::json!({
                "type": "input_audio_buffer.append",
                "audio": BASE64.encode(pcm16_le),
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
                "type": "input_audio_buffer.commit",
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

struct OpenAiEventStream {
    read: SplitStream<WsStream>,
}

#[derive(Debug, Deserialize)]
struct ServerEnvelope {
    #[serde(rename = "type")]
    kind: String,
    item_id: Option<String>,
    delta: Option<String>,
    transcript: Option<String>,
    language: Option<String>,
    error: Option<ServerErrorPayload>,
}

#[derive(Debug, Deserialize)]
struct ServerErrorPayload {
    code: Option<String>,
    message: Option<String>,
}

fn parse_server_event(text: &str) -> Result<Option<AsrRawEvent>, TranscriptionError> {
    let env: ServerEnvelope = serde_json::from_str(text)
        .map_err(|e| TranscriptionError::Protocol(format!("invalid server event JSON: {e}")))?;

    match env.kind.as_str() {
        "conversation.item.input_audio_transcription.delta" => {
            let Some(item_id) = env.item_id else {
                return Ok(None);
            };
            Ok(Some(AsrRawEvent::Delta {
                item_id,
                delta: env.delta.unwrap_or_default(),
                language: env.language,
            }))
        }
        "conversation.item.input_audio_transcription.completed" => {
            let Some(item_id) = env.item_id else {
                return Ok(None);
            };
            Ok(Some(AsrRawEvent::Completed {
                item_id,
                transcript: env.transcript.unwrap_or_default(),
                language: env.language,
            }))
        }
        "conversation.item.input_audio_transcription.failed" | "error" => {
            let err = env.error.unwrap_or(ServerErrorPayload {
                code: None,
                message: None,
            });
            let code = err.code.unwrap_or_else(|| "asr_error".into());
            let message = err
                .message
                .unwrap_or_else(|| "ASR server reported an error".into());
            let retryable = !matches!(
                code.as_str(),
                "invalid_api_key" | "unauthorized" | "invalid_request_error"
            );
            Ok(Some(AsrRawEvent::Error {
                code,
                message,
                retryable,
            }))
        }
        "input_audio_buffer.speech_started" => Ok(Some(AsrRawEvent::SpeechStarted)),
        "input_audio_buffer.speech_stopped" => Ok(Some(AsrRawEvent::SpeechStopped)),
        _ => Ok(None),
    }
}

impl AsrEventStream for OpenAiEventStream {
    fn next_event(&mut self) -> BoxFuture<'_, Result<Option<AsrRawEvent>, TranscriptionError>> {
        Box::pin(async move {
            while let Some(frame) = self.read.next().await {
                let msg = frame
                    .map_err(|e| TranscriptionError::Transport(format!("websocket read: {e}")))?;
                match msg {
                    Message::Text(txt) => {
                        if let Some(ev) = parse_server_event(&txt)? {
                            return Ok(Some(ev));
                        }
                    }
                    Message::Close(_) => return Ok(None),
                    Message::Ping(_)
                    | Message::Pong(_)
                    | Message::Binary(_)
                    | Message::Frame(_) => {}
                }
            }
            Ok(None)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use copilot_audio_core::Channel;
    use copilot_contracts::TranscriptionLanguageMode;
    use tokio::net::TcpListener;
    use tokio_tungstenite::accept_hdr_async;
    use tokio_tungstenite::tungstenite::handshake::server::{Request, Response};

    #[tokio::test]
    async fn streams_audio_and_parses_delta_and_completed_over_websocket() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();

        let server = tokio::spawn(async move {
            let (stream, _) = listener.accept().await.unwrap();
            let mut auth_seen = false;
            let ws = accept_hdr_async(stream, |req: &Request, resp: Response| {
                auth_seen = req
                    .headers()
                    .get("authorization")
                    .and_then(|v| v.to_str().ok())
                    == Some("Bearer ek_test_ws");
                Ok(resp)
            })
            .await
            .unwrap();
            assert!(auth_seen);

            let (mut write, mut read) = ws.split();

            // Send initial benign event (must be skipped by client)
            write
                .send(Message::Text(r#"{"type":"session.created"}"#.into()))
                .await
                .unwrap();

            // Receive append + commit from client
            let append = match read.next().await.unwrap().unwrap() {
                Message::Text(t) => serde_json::from_str::<serde_json::Value>(&t).unwrap(),
                other => panic!("unexpected frame: {other:?}"),
            };
            assert_eq!(append["type"], "input_audio_buffer.append");
            let decoded = BASE64.decode(append["audio"].as_str().unwrap()).unwrap();
            assert_eq!(decoded, vec![1, 2, 3, 4]);

            let commit = match read.next().await.unwrap().unwrap() {
                Message::Text(t) => serde_json::from_str::<serde_json::Value>(&t).unwrap(),
                other => panic!("unexpected frame: {other:?}"),
            };
            assert_eq!(commit["type"], "input_audio_buffer.commit");

            // Emit delta + completed
            write
                .send(Message::Text(
                    serde_json::json!({
                        "type": "conversation.item.input_audio_transcription.delta",
                        "item_id": "item_9",
                        "delta": "Hola ",
                        "language": "es"
                    })
                    .to_string()
                    .into(),
                ))
                .await
                .unwrap();
            write
                .send(Message::Text(
                    serde_json::json!({
                        "type": "conversation.item.input_audio_transcription.completed",
                        "item_id": "item_9",
                        "transcript": "Hola team",
                        "language": "es"
                    })
                    .to_string()
                    .into(),
                ))
                .await
                .unwrap();
            let _ = write.close().await;
        });

        let adapter = OpenAiRealtimeAdapter::new();
        let token = TranscriptionTokenResponse {
            provider: "openai".try_into().unwrap(),
            token: "ek_test_ws".try_into().unwrap(),
            expires_at: 2_000_000_000_000,
            endpoint: format!("ws://{addr}/v1/realtime?intent=transcription")
                .as_str()
                .try_into()
                .unwrap(),
            model: "gpt-4o-transcribe".try_into().unwrap(),
            sample_rate: 24_000,
        };
        let cfg = StreamConfig {
            channel: Channel::System,
            language: TranscriptionLanguageMode::Auto,
            vocabulary_prompt: String::new(),
            sample_rate: 24_000,
        };

        let mut conn = adapter.connect(&token, &cfg).await.unwrap();
        conn.sink.send_audio(&[1, 2, 3, 4]).await.unwrap();
        conn.sink.commit().await.unwrap();

        let ev1 = conn.events.next_event().await.unwrap().unwrap();
        assert_eq!(
            ev1,
            AsrRawEvent::Delta {
                item_id: "item_9".into(),
                delta: "Hola ".into(),
                language: Some("es".into()),
            }
        );

        let ev2 = conn.events.next_event().await.unwrap().unwrap();
        assert_eq!(
            ev2,
            AsrRawEvent::Completed {
                item_id: "item_9".into(),
                transcript: "Hola team".into(),
                language: Some("es".into()),
            }
        );

        assert!(conn.events.next_event().await.unwrap().is_none());
        server.await.unwrap();
    }
}
