//! Async WebSocket client forwarding normalized `TranscriptSegment`s to the
//! gateway's `/v1/realtime` endpoint (ADR-012, ADR-018).
//!
//! Never blocks transcription or UI if the gateway is unreachable: segments are
//! queued in a bounded channel and dropped if the buffer fills.

use std::thread::JoinHandle;
use std::time::Duration;

use copilot_contracts::{CopilotEvent, TranscriptSegment, TranscriptStatus};
use futures_util::SinkExt;
use serde::Deserialize;
use tokio::sync::{mpsc, watch};
use tokio_tungstenite::connect_async;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;

#[derive(Debug, Deserialize)]
struct AuthResponse {
    token: String,
}

fn to_ws_url(gateway_url: &str) -> String {
    let trimmed = gateway_url.trim_end_matches('/');
    let ws_base = if let Some(rest) = trimmed.strip_prefix("https://") {
        format!("wss://{rest}")
    } else if let Some(rest) = trimmed.strip_prefix("http://") {
        format!("ws://{rest}")
    } else {
        trimmed.to_string()
    };
    format!("{ws_base}/v1/realtime")
}

fn to_copilot_event(seg: TranscriptSegment) -> CopilotEvent {
    match seg.status {
        TranscriptStatus::Partial => CopilotEvent::TranscriptDelta(seg),
        TranscriptStatus::Final => CopilotEvent::TranscriptFinal(seg),
    }
}

/// Non-blocking forwarder that sends `transcript.delta` / `transcript.final`
/// events to the gateway over WebSocket.
pub struct GatewayRealtimeClient {
    tx: mpsc::Sender<TranscriptSegment>,
    shutdown_tx: Option<watch::Sender<bool>>,
    thread: Option<JoinHandle<()>>,
}

impl GatewayRealtimeClient {
    pub fn new(
        gateway_url: impl Into<String>,
        auth_token: Option<String>,
        api_key: Option<String>,
    ) -> Self {
        let gateway_url = gateway_url.into();
        let (tx, rx) = mpsc::channel::<TranscriptSegment>(128);
        let (shutdown_tx, shutdown_rx) = watch::channel(false);

        let thread = std::thread::Builder::new()
            .name("gateway-realtime-client".into())
            .spawn(move || {
                let rt = tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                    .expect("build realtime forwarder runtime");
                rt.block_on(run_forwarder(
                    gateway_url,
                    auth_token,
                    api_key,
                    rx,
                    shutdown_rx,
                ));
            })
            .expect("spawn gateway realtime client thread");

        Self {
            tx,
            shutdown_tx: Some(shutdown_tx),
            thread: Some(thread),
        }
    }

    /// Queues a segment for forwarding. Never blocks; drops if full.
    pub fn send(&self, segment: TranscriptSegment) {
        let _ = self.tx.try_send(segment);
    }

    pub fn shutdown(&mut self) {
        if let Some(tx) = self.shutdown_tx.take() {
            let _ = tx.send(true);
        }
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

impl Drop for GatewayRealtimeClient {
    fn drop(&mut self) {
        self.shutdown();
    }
}

async fn resolve_bearer(
    http: &reqwest::Client,
    gateway_url: &str,
    cached: &mut Option<String>,
    api_key: Option<&str>,
) -> Option<String> {
    if let Some(tok) = cached.as_ref().filter(|t| !t.is_empty()) {
        return Some(tok.clone());
    }
    let url = format!("{}/v1/auth/token", gateway_url.trim_end_matches('/'));
    let mut req = http
        .post(&url)
        .json(&serde_json::json!({ "subject": "desktop-realtime" }));
    if let Some(key) = api_key {
        req = req.header("x-api-key", key);
    }
    let resp = req.send().await.ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let parsed: AuthResponse = resp.json().await.ok()?;
    *cached = Some(parsed.token.clone());
    Some(parsed.token)
}

async fn run_forwarder(
    gateway_url: String,
    mut cached_token: Option<String>,
    api_key: Option<String>,
    mut rx: mpsc::Receiver<TranscriptSegment>,
    mut shutdown_rx: watch::Receiver<bool>,
) {
    let http = reqwest::Client::new();
    let ws_url = to_ws_url(&gateway_url);

    loop {
        if *shutdown_rx.borrow() {
            break;
        }
        let first_seg = tokio::select! {
            _ = shutdown_rx.changed() => break,
            seg = rx.recv() => match seg {
                Some(s) => s,
                None => break,
            }
        };

        let Some(token) =
            resolve_bearer(&http, &gateway_url, &mut cached_token, api_key.as_deref()).await
        else {
            tokio::select! {
                _ = shutdown_rx.changed() => break,
                _ = tokio::time::sleep(Duration::from_millis(500)) => continue,
            }
        };

        let Ok(mut req) = ws_url.as_str().into_client_request() else {
            break;
        };
        let Ok(auth_val) = format!("Bearer {token}").parse() else {
            break;
        };
        req.headers_mut().insert("Authorization", auth_val);

        let Ok((mut ws, _)) = connect_async(req).await else {
            cached_token = None;
            tokio::select! {
                _ = shutdown_rx.changed() => break,
                _ = tokio::time::sleep(Duration::from_millis(500)) => continue,
            }
        };

        let mut pending = Some(first_seg);
        loop {
            let seg = match pending.take() {
                Some(s) => s,
                None => tokio::select! {
                    _ = shutdown_rx.changed() => {
                        let _ = ws.close(None).await;
                        return;
                    }
                    next = rx.recv() => match next {
                        Some(s) => s,
                        None => {
                            let _ = ws.close(None).await;
                            return;
                        }
                    }
                },
            };

            let json = match serde_json::to_string(&to_copilot_event(seg)) {
                Ok(j) => j,
                Err(_) => continue,
            };
            if ws.send(Message::Text(json.into())).await.is_err() {
                break;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use copilot_contracts::TranscriptSource;
    use futures_util::StreamExt;
    use tokio::net::TcpListener;
    use tokio_tungstenite::accept_hdr_async;
    use tokio_tungstenite::tungstenite::handshake::server::{Request, Response};

    #[test]
    fn converts_http_urls_to_ws_realtime() {
        assert_eq!(
            to_ws_url("http://127.0.0.1:8080/"),
            "ws://127.0.0.1:8080/v1/realtime"
        );
        assert_eq!(
            to_ws_url("https://api.example.com"),
            "wss://api.example.com/v1/realtime"
        );
    }

    #[tokio::test]
    async fn forwards_delta_and_final_events_with_bearer_auth() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();

        let server = tokio::spawn(async move {
            let (stream, _) = listener.accept().await.unwrap();
            let mut auth_ok = false;
            let ws = accept_hdr_async(stream, |req: &Request, resp: Response| {
                auth_ok = req
                    .headers()
                    .get("authorization")
                    .and_then(|v| v.to_str().ok())
                    == Some("Bearer tok-rt-1");
                Ok(resp)
            })
            .await
            .unwrap();
            assert!(auth_ok);

            let (_write, mut read) = ws.split();
            let mut events = Vec::new();
            for _ in 0..2 {
                if let Some(Ok(Message::Text(txt))) = read.next().await {
                    let ev: CopilotEvent = serde_json::from_str(&txt).unwrap();
                    events.push(ev);
                }
            }
            events
        });

        let mut client =
            GatewayRealtimeClient::new(format!("http://{addr}"), Some("tok-rt-1".into()), None);

        client.send(TranscriptSegment {
            id: "system:1".try_into().unwrap(),
            session_id: "sess-1".try_into().unwrap(),
            source: TranscriptSource::System,
            text: "Hola".into(),
            timestamp: 100,
            status: TranscriptStatus::Partial,
            language: Some("es".into()),
        });
        client.send(TranscriptSegment {
            id: "system:1".try_into().unwrap(),
            session_id: "sess-1".try_into().unwrap(),
            source: TranscriptSource::System,
            text: "Hola mundo".into(),
            timestamp: 100,
            status: TranscriptStatus::Final,
            language: Some("es".into()),
        });

        let events = server.await.unwrap();
        assert_eq!(events.len(), 2);
        assert!(matches!(events[0], CopilotEvent::TranscriptDelta(_)));
        assert!(matches!(events[1], CopilotEvent::TranscriptFinal(_)));

        client.shutdown();
    }
}
