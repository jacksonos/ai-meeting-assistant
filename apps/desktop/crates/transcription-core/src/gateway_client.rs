//! HTTP client for requesting ephemeral ASR tokens from the AI Gateway.

use std::sync::Mutex;

use copilot_contracts::{TranscriptionTokenRequest, TranscriptionTokenResponse};
use serde::Deserialize;

use crate::TranscriptionError;
use crate::provider::{BoxFuture, TokenClient};

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct AuthTokenResponse {
    token: String,
}

#[derive(Debug, Deserialize)]
struct GatewayErrorBody {
    code: Option<String>,
    message: Option<String>,
}

/// Calls `POST /v1/auth/token` and `POST /v1/transcription/token` on the gateway.
pub struct GatewayTokenClient {
    http: reqwest::Client,
    base_url: String,
    api_key: Option<String>,
    bearer: Mutex<Option<String>>,
}

impl GatewayTokenClient {
    pub fn new(
        gateway_url: impl Into<String>,
        auth_token: Option<String>,
        api_key: Option<String>,
    ) -> Self {
        Self {
            http: reqwest::Client::new(),
            base_url: gateway_url.into().trim_end_matches('/').to_string(),
            api_key,
            bearer: Mutex::new(auth_token),
        }
    }

    async fn fetch_bearer(&self) -> Result<String, TranscriptionError> {
        let url = format!("{}/v1/auth/token", self.base_url);
        let mut req = self.http.post(&url).json(&serde_json::json!({
            "subject": "desktop-app"
        }));
        if let Some(key) = &self.api_key {
            req = req.header("x-api-key", key);
        }
        let resp = req
            .send()
            .await
            .map_err(|e| TranscriptionError::Gateway(format!("auth request failed: {e}")))?;
        let status = resp.status();
        if status == reqwest::StatusCode::UNAUTHORIZED {
            return Err(TranscriptionError::Unauthorized(
                "gateway rejected API key".into(),
            ));
        }
        if !status.is_success() {
            return Err(TranscriptionError::Gateway(format!(
                "gateway auth returned HTTP {status}"
            )));
        }
        let parsed: AuthTokenResponse = resp
            .json()
            .await
            .map_err(|e| TranscriptionError::Gateway(format!("invalid auth response: {e}")))?;
        *self.bearer.lock().unwrap_or_else(|e| e.into_inner()) = Some(parsed.token.clone());
        Ok(parsed.token)
    }

    async fn ensure_bearer(&self) -> Result<String, TranscriptionError> {
        let existing = self
            .bearer
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone();
        match existing {
            Some(tok) if !tok.is_empty() => Ok(tok),
            _ => self.fetch_bearer().await,
        }
    }

    async fn post_transcription_token(
        &self,
        bearer: &str,
        request: &TranscriptionTokenRequest,
    ) -> Result<reqwest::Response, TranscriptionError> {
        let url = format!("{}/v1/transcription/token", self.base_url);
        self.http
            .post(&url)
            .bearer_auth(bearer)
            .json(request)
            .send()
            .await
            .map_err(|e| TranscriptionError::Gateway(format!("token request failed: {e}")))
    }
}

impl TokenClient for GatewayTokenClient {
    fn request_token<'a>(
        &'a self,
        request: &'a TranscriptionTokenRequest,
    ) -> BoxFuture<'a, Result<TranscriptionTokenResponse, TranscriptionError>> {
        Box::pin(async move {
            let mut bearer = self.ensure_bearer().await?;
            let mut resp = self.post_transcription_token(&bearer, request).await?;

            if resp.status() == reqwest::StatusCode::UNAUTHORIZED {
                bearer = self.fetch_bearer().await?;
                resp = self.post_transcription_token(&bearer, request).await?;
            }

            let status = resp.status();
            if status.is_success() {
                return resp
                    .json::<TranscriptionTokenResponse>()
                    .await
                    .map_err(|e| {
                        TranscriptionError::Gateway(format!("invalid token response: {e}"))
                    });
            }

            let err_body = resp.json::<GatewayErrorBody>().await.ok();
            let msg = err_body
                .as_ref()
                .and_then(|b| b.message.clone())
                .unwrap_or_else(|| format!("gateway returned HTTP {status}"));
            let code = err_body.and_then(|b| b.code).unwrap_or_default();

            match status {
                reqwest::StatusCode::UNAUTHORIZED => Err(TranscriptionError::Unauthorized(msg)),
                reqwest::StatusCode::TOO_MANY_REQUESTS => Err(TranscriptionError::RateLimited(msg)),
                reqwest::StatusCode::BAD_REQUEST => Err(TranscriptionError::Config(msg)),
                reqwest::StatusCode::SERVICE_UNAVAILABLE if code == "PROVIDER_NOT_CONFIGURED" => {
                    Err(TranscriptionError::Provider(msg))
                }
                _ => Err(TranscriptionError::Gateway(msg)),
            }
        })
    }
}
