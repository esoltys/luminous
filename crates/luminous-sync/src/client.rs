use crate::clock::DeviceId;
use crate::crypto::EncryptedOp;
use crate::error::SyncError;
use crate::ops::{OpId, SyncOp};
use reqwest::header::{AUTHORIZATION, CONTENT_TYPE};
use serde::{Deserialize, Serialize};
use std::time::Duration;

const DEFAULT_TIMEOUT: Duration = Duration::from_secs(30);
const DEFAULT_PULL_LIMIT: usize = 500;

/// Wire representation of a synced operation: plain JSON (managed mode) or
/// client-side encrypted (E2EE mode).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "mode", rename_all = "snake_case")]
pub enum WireOp {
    Plain { op: Box<SyncOp> },
    Encrypted { op: EncryptedOp },
}

impl WireOp {
    /// Returns the operation's idempotent `op_id`.
    pub fn op_id(&self) -> &OpId {
        match self {
            WireOp::Plain { op } => &op.op_id,
            WireOp::Encrypted { op } => &op.op_id,
        }
    }
}

#[derive(Debug, Serialize, Deserialize)]
pub struct PushRequest {
    pub device_id: DeviceId,
    pub ops: Vec<WireOp>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct PushResponse {
    pub accepted: usize,
    pub duplicate: usize,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct PullResponse {
    pub ops: Vec<WireOp>,
    pub next_cursor: Option<String>,
    pub has_more: bool,
}

/// HTTP client for the Luminous hosted sync service (`/v1/ops/*`).
///
/// Uses `reqwest` with `rustls` so connections inherit the process-wide
/// `X25519MLKEM768` post-quantum TLS provider when running inside Luminous.
#[derive(Clone)]
pub struct SyncClient {
    base_url: String,
    auth_token: Option<String>,
    http: reqwest::Client,
}

impl SyncClient {
    /// Creates a new [`SyncClient`] targeting `base_url`.
    pub fn new(base_url: impl Into<String>, auth_token: Option<String>) -> Result<Self, SyncError> {
        let base_url = base_url.into().trim_end_matches('/').to_string();
        if base_url.is_empty() {
            return Err(SyncError::InvalidInput(
                "sync base_url must not be empty".to_string(),
            ));
        }
        let http = reqwest::Client::builder()
            .timeout(DEFAULT_TIMEOUT)
            .build()
            .map_err(|e| SyncError::Network(e.to_string()))?;
        Ok(Self {
            base_url,
            auth_token,
            http,
        })
    }

    /// Pushes a batch of operations to `/v1/ops/push`.
    ///
    /// Retrying the same batch is safe: the server deduplicates by `op_id`.
    pub async fn push(
        &self,
        device_id: &DeviceId,
        ops: &[WireOp],
    ) -> Result<PushResponse, SyncError> {
        if ops.is_empty() {
            return Ok(PushResponse {
                accepted: 0,
                duplicate: 0,
            });
        }
        let url = format!("{}/v1/ops/push", self.base_url);
        let req_body = PushRequest {
            device_id: device_id.clone(),
            ops: ops.to_vec(),
        };
        let mut req = self
            .http
            .post(&url)
            .header(CONTENT_TYPE, "application/json")
            .json(&req_body);
        if let Some(token) = &self.auth_token {
            req = req.header(AUTHORIZATION, format!("Bearer {token}"));
        }

        let resp = req
            .send()
            .await
            .map_err(|e| SyncError::Network(e.to_string()))?;
        let status = resp.status();
        if !status.is_success() {
            let msg = resp.text().await.unwrap_or_default();
            if status.is_server_error() {
                return Err(SyncError::Network(format!("HTTP {status}: {msg}")));
            }
            return Err(SyncError::Server {
                status: status.as_u16(),
                message: msg,
            });
        }

        resp.json::<PushResponse>()
            .await
            .map_err(|e| SyncError::Network(e.to_string()))
    }

    /// Pulls operations after `cursor` from `/v1/ops/pull`.
    pub async fn pull(&self, cursor: Option<&str>) -> Result<PullResponse, SyncError> {
        let mut url = format!("{}/v1/ops/pull?limit={DEFAULT_PULL_LIMIT}", self.base_url);
        if let Some(c) = cursor {
            if !c.is_empty() {
                url.push_str("&since=");
                url.push_str(c);
            }
        }

        let mut req = self.http.get(&url);
        if let Some(token) = &self.auth_token {
            req = req.header(AUTHORIZATION, format!("Bearer {token}"));
        }

        let resp = req
            .send()
            .await
            .map_err(|e| SyncError::Network(e.to_string()))?;
        let status = resp.status();
        if !status.is_success() {
            let msg = resp.text().await.unwrap_or_default();
            if status.is_server_error() {
                return Err(SyncError::Network(format!("HTTP {status}: {msg}")));
            }
            return Err(SyncError::Server {
                status: status.as_u16(),
                message: msg,
            });
        }

        resp.json::<PullResponse>()
            .await
            .map_err(|e| SyncError::Network(e.to_string()))
    }

    /// Returns the SSE stream URL for live change notifications.
    pub fn stream_url(&self, cursor: Option<&str>) -> String {
        match cursor {
            Some(c) if !c.is_empty() => format!("{}/v1/ops/stream?since={c}", self.base_url),
            _ => format!("{}/v1/ops/stream", self.base_url),
        }
    }
}
