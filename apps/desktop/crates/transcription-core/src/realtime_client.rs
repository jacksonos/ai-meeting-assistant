//! Bidirectional WebSocket + REST client for `/v1/realtime` and `/v1/suggestions`
//! (ADR-012, ADR-018, ADR-019).
//!
//! Never blocks transcription or UI if the gateway is unreachable.

use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::Duration;

use copilot_contracts::{
    CopilotEvent, ModelProfile, ModelsResponse, Suggestion, SuggestionDepth, SuggestionStyle,
    TranscriptSegment, TranscriptStatus, TranscriptionLanguageMode,
};
use futures_util::{SinkExt, StreamExt};
use serde::{Deserialize, Serialize};
use tokio::sync::{mpsc, watch};
use tokio_tungstenite::connect_async;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;

pub type EventCb = Box<dyn Fn(CopilotEvent) + Send + Sync>;

#[derive(Debug, Deserialize)]
struct AuthResponse {
    token: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SuggestionRequestPayload {
    pub session_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub question: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub style: Option<SuggestionStyle>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub depth: Option<SuggestionDepth>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub language: Option<TranscriptionLanguageMode>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model_profile: Option<ModelProfile>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SuggestionPreferencesPayload {
    pub style: SuggestionStyle,
    pub depth: SuggestionDepth,
    pub language: TranscriptionLanguageMode,
    pub model_profile: ModelProfile,
}

impl Default for SuggestionPreferencesPayload {
    fn default() -> Self {
        Self {
            style: SuggestionStyle::Technical,
            depth: SuggestionDepth::Medium,
            language: TranscriptionLanguageMode::Auto,
            model_profile: ModelProfile::UltraFast,
        }
    }
}

/// Runs `fut` to completion on the client's private runtime.
///
/// Tauri `async` commands call the blocking client methods from a Tokio worker
/// thread; a plain `Runtime::block_on` there panics ("Cannot start a runtime
/// from within a runtime"). `block_in_place` hands the worker's tasks off first.
fn run_blocking<F: std::future::Future>(rt: &tokio::runtime::Runtime, fut: F) -> F::Output {
    match tokio::runtime::Handle::try_current() {
        Ok(h) if h.runtime_flavor() == tokio::runtime::RuntimeFlavor::MultiThread => {
            tokio::task::block_in_place(|| rt.block_on(fut))
        }
        _ => rt.block_on(fut),
    }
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

/// Non-blocking bidirectional client for `/v1/realtime` and `/v1/suggestions`.
pub struct GatewayRealtimeClient {
    gateway_url: String,
    api_key: Option<String>,
    http: reqwest::Client,
    bearer: Arc<Mutex<Option<String>>>,
    on_event: Arc<Mutex<Option<EventCb>>>,
    tx: mpsc::Sender<TranscriptSegment>,
    rt: Option<tokio::runtime::Runtime>,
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
        let bearer = Arc::new(Mutex::new(auth_token));
        let on_event: Arc<Mutex<Option<EventCb>>> = Arc::new(Mutex::new(None));
        let rt = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(1)
            .enable_all()
            .build()
            .expect("build realtime client runtime");

        let url_bg = gateway_url.clone();
        let key_bg = api_key.clone();
        let bearer_bg = Arc::clone(&bearer);
        let cb_bg = Arc::clone(&on_event);
        let handle = rt.handle().clone();

        let thread = std::thread::Builder::new()
            .name("gateway-realtime-client".into())
            .spawn(move || {
                handle.block_on(run_forwarder(
                    url_bg,
                    bearer_bg,
                    key_bg,
                    cb_bg,
                    rx,
                    shutdown_rx,
                ));
            })
            .expect("spawn gateway realtime client thread");

        Self {
            gateway_url,
            api_key,
            http: reqwest::Client::new(),
            bearer,
            on_event,
            tx,
            rt: Some(rt),
            shutdown_tx: Some(shutdown_tx),
            thread: Some(thread),
        }
    }

    pub fn on_event(&self, cb: EventCb) {
        *self.on_event.lock().unwrap_or_else(|e| e.into_inner()) = Some(cb);
    }

    /// Queues a segment for forwarding. Never blocks; drops if full.
    pub fn send(&self, segment: TranscriptSegment) {
        let _ = self.tx.try_send(segment);
    }

    pub fn request_suggestion(
        &self,
        payload: SuggestionRequestPayload,
    ) -> Result<Suggestion, String> {
        let rt = self
            .rt
            .as_ref()
            .ok_or_else(|| "Cliente realtime detenido".to_string())?;
        let url = format!("{}/v1/suggestions", self.gateway_url.trim_end_matches('/'));
        run_blocking(rt, async {
            let token = resolve_bearer(
                &self.http,
                &self.gateway_url,
                &self.bearer,
                self.api_key.as_deref(),
            )
            .await
            .ok_or_else(|| "No se pudo autenticar con el gateway".to_string())?;

            let resp = self
                .http
                .post(&url)
                .bearer_auth(token)
                .json(&payload)
                .send()
                .await
                .map_err(|e| format!("Error al solicitar sugerencia: {e}"))?;

            if !resp.status().is_success() {
                return Err(format!("El gateway devolvió HTTP {}", resp.status()));
            }
            resp.json::<Suggestion>()
                .await
                .map_err(|e| format!("Respuesta inválida del gateway: {e}"))
        })
    }

    pub fn cancel_suggestion(&self, session_id: &str) -> Result<(), String> {
        let rt = self
            .rt
            .as_ref()
            .ok_or_else(|| "Cliente realtime detenido".to_string())?;
        let url = format!(
            "{}/v1/suggestions/{session_id}/cancel",
            self.gateway_url.trim_end_matches('/')
        );
        run_blocking(rt, async {
            let token = resolve_bearer(
                &self.http,
                &self.gateway_url,
                &self.bearer,
                self.api_key.as_deref(),
            )
            .await
            .ok_or_else(|| "No se pudo autenticar con el gateway".to_string())?;

            let resp = self
                .http
                .post(&url)
                .bearer_auth(token)
                .send()
                .await
                .map_err(|e| format!("Error al cancelar sugerencia: {e}"))?;

            if !resp.status().is_success() {
                return Err(format!("El gateway devolvió HTTP {}", resp.status()));
            }
            Ok(())
        })
    }

    pub fn set_preferences(
        &self,
        prefs: &SuggestionPreferencesPayload,
    ) -> Result<SuggestionPreferencesPayload, String> {
        let rt = self
            .rt
            .as_ref()
            .ok_or_else(|| "Cliente realtime detenido".to_string())?;
        let url = format!(
            "{}/v1/suggestions/preferences",
            self.gateway_url.trim_end_matches('/')
        );
        run_blocking(rt, async {
            let token = resolve_bearer(
                &self.http,
                &self.gateway_url,
                &self.bearer,
                self.api_key.as_deref(),
            )
            .await
            .ok_or_else(|| "No se pudo autenticar con el gateway".to_string())?;

            let resp = self
                .http
                .put(&url)
                .bearer_auth(token)
                .json(prefs)
                .send()
                .await
                .map_err(|e| format!("Error al guardar preferencias: {e}"))?;

            if !resp.status().is_success() {
                return Err(format!("El gateway devolvió HTTP {}", resp.status()));
            }
            resp.json::<SuggestionPreferencesPayload>()
                .await
                .map_err(|e| format!("Respuesta inválida del gateway: {e}"))
        })
    }

    pub fn list_models(&self) -> Result<ModelsResponse, String> {
        let rt = self
            .rt
            .as_ref()
            .ok_or_else(|| "Cliente realtime detenido".to_string())?;
        let url = format!("{}/v1/models", self.gateway_url.trim_end_matches('/'));
        run_blocking(rt, async {
            let token = resolve_bearer(
                &self.http,
                &self.gateway_url,
                &self.bearer,
                self.api_key.as_deref(),
            )
            .await
            .ok_or_else(|| "No se pudo autenticar con el gateway".to_string())?;

            let resp = self
                .http
                .get(&url)
                .bearer_auth(token)
                .send()
                .await
                .map_err(|e| format!("Error al listar modelos: {e}"))?;

            if !resp.status().is_success() {
                return Err(format!("El gateway devolvió HTTP {}", resp.status()));
            }
            resp.json::<ModelsResponse>()
                .await
                .map_err(|e| format!("Respuesta inválida del gateway: {e}"))
        })
    }

    pub fn fetch_update_manifest(
        &self,
        manifest_url: &str,
    ) -> Result<(String, Option<String>, Option<String>), String> {
        let rt = self
            .rt
            .as_ref()
            .ok_or_else(|| "Cliente realtime detenido".to_string())?;
        #[derive(Deserialize)]
        struct Manifest {
            version: String,
            url: Option<String>,
            notes: Option<String>,
        }
        run_blocking(rt, async {
            let resp = self
                .http
                .get(manifest_url)
                .send()
                .await
                .map_err(|e| format!("No se pudo consultar actualizaciones: {e}"))?;
            if !resp.status().is_success() {
                return Err(format!(
                    "Servidor de actualizaciones devolvió HTTP {}",
                    resp.status()
                ));
            }
            let m = resp
                .json::<Manifest>()
                .await
                .map_err(|e| format!("Manifiesto de actualización inválido: {e}"))?;
            Ok((m.version, m.url, m.notes))
        })
    }

    pub fn shutdown(&mut self) {
        if let Some(tx) = self.shutdown_tx.take() {
            let _ = tx.send(true);
        }
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
        if let Some(rt) = self.rt.take() {
            if tokio::runtime::Handle::try_current().is_ok() {
                rt.shutdown_background();
            } else {
                drop(rt);
            }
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
    bearer_slot: &Arc<Mutex<Option<String>>>,
    api_key: Option<&str>,
) -> Option<String> {
    if let Some(tok) = bearer_slot
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .as_ref()
        .filter(|t| !t.is_empty())
    {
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
    *bearer_slot.lock().unwrap_or_else(|e| e.into_inner()) = Some(parsed.token.clone());
    Some(parsed.token)
}

async fn run_forwarder(
    gateway_url: String,
    bearer_slot: Arc<Mutex<Option<String>>>,
    api_key: Option<String>,
    on_event: Arc<Mutex<Option<EventCb>>>,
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
            resolve_bearer(&http, &gateway_url, &bearer_slot, api_key.as_deref()).await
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

        let Ok((ws, _)) = connect_async(req).await else {
            *bearer_slot.lock().unwrap_or_else(|e| e.into_inner()) = None;
            tokio::select! {
                _ = shutdown_rx.changed() => break,
                _ = tokio::time::sleep(Duration::from_millis(500)) => continue,
            }
        };

        let (mut write, mut read) = ws.split();
        let mut pending = Some(first_seg);

        loop {
            if let Some(seg) = pending.take() {
                if let Ok(json) = serde_json::to_string(&to_copilot_event(seg))
                    && write.send(Message::Text(json.into())).await.is_err()
                {
                    break;
                }
                continue;
            }

            tokio::select! {
                _ = shutdown_rx.changed() => {
                    let _ = write.close().await;
                    return;
                }
                next = rx.recv() => match next {
                    Some(seg) => {
                        pending = Some(seg);
                    }
                    None => {
                        let _ = write.close().await;
                        return;
                    }
                },
                incoming = read.next() => match incoming {
                    Some(Ok(Message::Text(txt))) => {
                        if let Ok(ev) = serde_json::from_str::<CopilotEvent>(&txt)
                            && let Some(cb) = on_event.lock().unwrap_or_else(|e| e.into_inner()).as_ref()
                        {
                            cb(ev);
                        }
                    }
                    Some(Ok(Message::Close(_))) | None | Some(Err(_)) => break,
                    Some(Ok(_)) => {}
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use copilot_contracts::TranscriptSource;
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
    async fn forwards_transcripts_and_receives_suggestion_events() {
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

            let (mut write, mut read) = ws.split();
            let mut events = Vec::new();
            for _ in 0..2 {
                if let Some(Ok(Message::Text(txt))) = read.next().await {
                    let ev: CopilotEvent = serde_json::from_str(&txt).unwrap();
                    events.push(ev);
                }
            }

            let suggestion_ev = serde_json::json!({
                "type": "suggestion.completed",
                "payload": {
                    "id": "sug-1",
                    "sessionId": "sess-1",
                    "questionId": "q-1",
                    "style": "technical",
                    "depth": "medium",
                    "modelId": "openai:gpt-4o",
                    "status": "completed",
                    "alternatives": [
                        { "rank": 1, "label": "Opción 1", "text": "Respuesta 1" }
                    ],
                    "timestamp": 200
                }
            });
            write
                .send(Message::Text(suggestion_ev.to_string().into()))
                .await
                .unwrap();
            events
        });

        let mut client =
            GatewayRealtimeClient::new(format!("http://{addr}"), Some("tok-rt-1".into()), None);

        let inbound = Arc::new(Mutex::new(Vec::<CopilotEvent>::new()));
        let inbound_cb = Arc::clone(&inbound);
        client.on_event(Box::new(move |ev| {
            inbound_cb.lock().unwrap().push(ev);
        }));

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

        let deadline = std::time::Instant::now() + Duration::from_secs(2);
        while std::time::Instant::now() < deadline {
            if !inbound.lock().unwrap().is_empty() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        assert!(matches!(
            inbound.lock().unwrap().first(),
            Some(CopilotEvent::SuggestionCompleted(_))
        ));

        client.shutdown();
    }

    /// Regression: Tauri `async` commands call the blocking methods from inside a
    /// multi-thread Tokio runtime, which used to panic with a nested `block_on`.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn blocking_methods_do_not_panic_inside_a_runtime() {
        let mut client = GatewayRealtimeClient::new("http://127.0.0.1:1", None, None);
        // Unreachable gateway: must return an error, not panic.
        assert!(client.list_models().is_err());
        client.shutdown();
    }
}
