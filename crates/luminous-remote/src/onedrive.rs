//! Microsoft Entra OAuth2 (PKCE) and Microsoft Graph REST client.
//!
//! Pure protocol layer with no Tauri or SQLite dependency: handles PKCE
//! challenge/URL construction, token exchange/refresh, `id_token` claim
//! extraction, `@odata.nextLink` paging, `Retry-After` throttling, and
//! single-retry `401` token refresh.

use std::fmt;
use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;
use std::time::Duration;

use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use percent_encoding::{utf8_percent_encode, NON_ALPHANUMERIC};
use rand::Rng;
use reqwest::{Method, StatusCode};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

pub const DEFAULT_AUTHORITY: &str = "https://login.microsoftonline.com/common/oauth2/v2.0";
pub const DEFAULT_GRAPH_BASE_URL: &str = "https://graph.microsoft.com/v1.0";
pub const SIGN_IN_SCOPES: &[&str] = &["openid", "offline_access"];

const MAX_THROTTLE_RETRIES: usize = 3;
const MAX_RETRY_AFTER_SECS: u64 = 60;

/// Boxed future alias so `TokenSource` stays object-safe without `async_trait`.
pub type BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// Provides bearer access tokens to [`GraphClient`].
pub trait TokenSource: Send + Sync {
    /// Returns a currently valid access token, refreshing silently if needed.
    fn access_token(&self) -> BoxFuture<'_, Result<String, GraphError>>;

    /// Forces a token refresh after a `401 Unauthorized` response.
    fn force_refresh(&self) -> BoxFuture<'_, Result<String, GraphError>>;
}

/// Structured errors from Entra OAuth or Microsoft Graph, mapped to plain-language
/// categories at the UI edge.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GraphError {
    /// Network unreachable, DNS failure, or request timeout.
    Offline,
    /// User cancelled or declined the Microsoft consent prompt.
    ConsentDeclined,
    /// Tenant admin or Conditional Access policy blocks the app.
    OrgBlocked(String),
    /// The signed-in Microsoft account has no OneDrive provisioned.
    NoOneDrive,
    /// Access/refresh token is missing or expired and cannot be refreshed.
    AuthRequired,
    /// Throttled repeatedly beyond the retry budget.
    Throttled,
    /// Other Graph / OAuth error with a human-readable detail.
    Http { status: u16, message: String },
}

impl fmt::Display for GraphError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Offline => write!(f, "Network is offline or unreachable"),
            Self::ConsentDeclined => {
                write!(f, "Microsoft sign-in or permission consent was declined")
            }
            Self::OrgBlocked(detail) => write!(f, "Organization policy blocks this app: {detail}"),
            Self::NoOneDrive => write!(f, "No OneDrive is available on this Microsoft account"),
            Self::AuthRequired => write!(f, "Microsoft sign-in is required"),
            Self::Throttled => write!(f, "Microsoft Graph rate limit exceeded"),
            Self::Http { status, message } => write!(f, "HTTP {status}: {message}"),
        }
    }
}

impl std::error::Error for GraphError {}

/// PKCE verifier + S256 challenge pair.
#[derive(Debug, Clone)]
pub struct PkcePair {
    pub verifier: String,
    pub challenge: String,
}

impl PkcePair {
    /// Generates a cryptographically random 43-char URL-safe verifier and its
    /// `S256` challenge.
    pub fn generate() -> Self {
        let mut bytes = [0u8; 32];
        rand::rng().fill_bytes(&mut bytes);
        let verifier = URL_SAFE_NO_PAD.encode(bytes);
        let digest = Sha256::digest(verifier.as_bytes());
        let challenge = URL_SAFE_NO_PAD.encode(digest);
        Self {
            verifier,
            challenge,
        }
    }
}

fn encode_component(value: &str) -> String {
    utf8_percent_encode(value, NON_ALPHANUMERIC).to_string()
}

/// Builds the Microsoft Entra v2.0 authorization URL with PKCE.
pub fn build_authorize_url(
    authority: &str,
    client_id: &str,
    redirect_uri: &str,
    scopes: &[&str],
    state: &str,
    code_challenge: &str,
    login_hint: Option<&str>,
) -> String {
    let base = authority.trim_end_matches('/');
    let scope_str = scopes.join(" ");
    let mut url = format!(
        "{base}/authorize?client_id={}&response_type=code&redirect_uri={}&response_mode=query&scope={}&state={}&code_challenge={}&code_challenge_method=S256",
        encode_component(client_id),
        encode_component(redirect_uri),
        encode_component(&scope_str),
        encode_component(state),
        encode_component(code_challenge),
    );
    if let Some(hint) = login_hint.filter(|s| !s.is_empty()) {
        url.push_str("&login_hint=");
        url.push_str(&encode_component(hint));
    }
    url
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct TokenResponse {
    pub access_token: String,
    #[serde(default)]
    pub refresh_token: Option<String>,
    #[serde(default = "default_expires_in")]
    pub expires_in: u64,
    #[serde(default)]
    pub scope: Option<String>,
    #[serde(default)]
    pub id_token: Option<String>,
}

fn default_expires_in() -> u64 {
    3600
}

#[derive(Debug, Clone, Default, Deserialize, Serialize, PartialEq, Eq)]
pub struct IdTokenClaims {
    #[serde(default)]
    pub sub: Option<String>,
    #[serde(default)]
    pub oid: Option<String>,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub preferred_username: Option<String>,
    #[serde(default)]
    pub email: Option<String>,
}

/// Extracts display name and email/UPN from a Microsoft Entra `id_token` JWT.
///
/// The token arrives directly over TLS from Entra's token endpoint, so decoding
/// its base64url payload gives us account identity without needing `User.Read`.
pub fn parse_id_token_claims(id_token: &str) -> Option<IdTokenClaims> {
    let payload = id_token.split('.').nth(1)?;
    let decoded = URL_SAFE_NO_PAD.decode(payload).ok()?;
    serde_json::from_slice(&decoded).ok()
}

#[derive(Debug, Deserialize)]
struct EntraErrorBody {
    #[serde(default)]
    error: String,
    #[serde(default)]
    error_description: String,
    #[serde(default)]
    error_codes: Vec<u64>,
}

fn map_entra_error(status: StatusCode, body: &str) -> GraphError {
    if let Ok(parsed) = serde_json::from_str::<EntraErrorBody>(body) {
        let err = parsed.error.as_str();
        // AADSTS50105: user not assigned; AADSTS53003: conditional access;
        // AADSTS65001 / unauthorized_client: admin consent required / org blocked.
        if err == "access_denied" {
            return GraphError::ConsentDeclined;
        }
        if err == "unauthorized_client"
            || parsed
                .error_codes
                .iter()
                .any(|c| matches!(c, 50105 | 53003 | 65002 | 700016))
        {
            return GraphError::OrgBlocked(parsed.error_description);
        }
        if err == "invalid_grant" {
            return GraphError::AuthRequired;
        }
        return GraphError::Http {
            status: status.as_u16(),
            message: if parsed.error_description.is_empty() {
                parsed.error
            } else {
                parsed.error_description
            },
        };
    }
    GraphError::Http {
        status: status.as_u16(),
        message: body.to_string(),
    }
}

/// Exchanges an authorization code + PKCE verifier for access/refresh tokens.
pub async fn exchange_code(
    http: &reqwest::Client,
    authority: &str,
    client_id: &str,
    redirect_uri: &str,
    code: &str,
    code_verifier: &str,
) -> Result<TokenResponse, GraphError> {
    let url = format!("{}/token", authority.trim_end_matches('/'));
    let params = [
        ("client_id", client_id),
        ("grant_type", "authorization_code"),
        ("code", code),
        ("redirect_uri", redirect_uri),
        ("code_verifier", code_verifier),
    ];
    send_token_request(http, &url, &params).await
}

/// Refreshes tokens using a stored `refresh_token` (optionally requesting additional scopes).
pub async fn refresh_tokens(
    http: &reqwest::Client,
    authority: &str,
    client_id: &str,
    refresh_token: &str,
    scopes: Option<&[&str]>,
) -> Result<TokenResponse, GraphError> {
    let url = format!("{}/token", authority.trim_end_matches('/'));
    let scope_joined = scopes.map(|s| s.join(" "));
    let mut params = vec![
        ("client_id", client_id),
        ("grant_type", "refresh_token"),
        ("refresh_token", refresh_token),
    ];
    if let Some(ref s) = scope_joined {
        params.push(("scope", s.as_str()));
    }
    send_token_request(http, &url, &params).await
}

async fn send_token_request(
    http: &reqwest::Client,
    url: &str,
    params: &[(&str, &str)],
) -> Result<TokenResponse, GraphError> {
    let resp = http
        .post(url)
        .form(params)
        .send()
        .await
        .map_err(map_reqwest_error)?;
    let status = resp.status();
    let text = resp.text().await.map_err(map_reqwest_error)?;
    if !status.is_success() {
        return Err(map_entra_error(status, &text));
    }
    serde_json::from_str::<TokenResponse>(&text).map_err(|e| GraphError::Http {
        status: status.as_u16(),
        message: format!("Invalid token response: {e}"),
    })
}

fn map_reqwest_error(err: reqwest::Error) -> GraphError {
    if err.is_connect() || err.is_timeout() {
        GraphError::Offline
    } else {
        GraphError::Http {
            status: err.status().map(|s| s.as_u16()).unwrap_or(0),
            message: err.to_string(),
        }
    }
}

#[derive(Debug, Deserialize)]
struct GraphErrorEnvelope {
    error: GraphErrorDetail,
}

#[derive(Debug, Deserialize)]
struct GraphErrorDetail {
    #[serde(default)]
    code: String,
    #[serde(default)]
    message: String,
}

fn map_graph_error(status: StatusCode, body: &str) -> GraphError {
    if let Ok(env) = serde_json::from_str::<GraphErrorEnvelope>(body) {
        let code_lower = env.error.code.to_ascii_lowercase();
        let msg_lower = env.error.message.to_ascii_lowercase();
        if code_lower == "accessdenied" {
            return GraphError::ConsentDeclined;
        }
        if (code_lower == "itemnotfound" && msg_lower.contains("onedrive"))
            || msg_lower.contains("site could not be found")
            || msg_lower.contains("my site")
        {
            return GraphError::NoOneDrive;
        }
        return GraphError::Http {
            status: status.as_u16(),
            message: if env.error.message.is_empty() {
                env.error.code
            } else {
                env.error.message
            },
        };
    }
    GraphError::Http {
        status: status.as_u16(),
        message: body.to_string(),
    }
}

#[derive(Debug, Deserialize)]
struct PagedResponse<T> {
    value: Vec<T>,
    #[serde(rename = "@odata.nextLink", default)]
    next_link: Option<String>,
}

/// Shared Microsoft Graph client used by all OneDrive features.
///
/// Owns bearer token injection, silent `401` refresh + retry, `Retry-After`
/// throttling backoff, and `@odata.nextLink` paging.
#[derive(Clone)]
pub struct GraphClient {
    http: reqwest::Client,
    token_source: Arc<dyn TokenSource>,
    base_url: String,
    default_retry_delay: Duration,
}

impl GraphClient {
    pub fn new(token_source: Arc<dyn TokenSource>) -> Self {
        Self::with_base_url(token_source, DEFAULT_GRAPH_BASE_URL)
    }

    pub fn with_base_url(token_source: Arc<dyn TokenSource>, base_url: impl Into<String>) -> Self {
        let http = reqwest::Client::builder()
            .timeout(Duration::from_secs(30))
            .build()
            .expect("GraphClient reqwest::Client");
        Self {
            http,
            token_source,
            base_url: base_url.into().trim_end_matches('/').to_string(),
            default_retry_delay: Duration::from_secs(1),
        }
    }

    #[cfg(test)]
    fn with_retry_delay(mut self, delay: Duration) -> Self {
        self.default_retry_delay = delay;
        self
    }

    fn resolve_url(&self, path_or_url: &str) -> String {
        if path_or_url.starts_with("https://") || path_or_url.starts_with("http://") {
            path_or_url.to_string()
        } else {
            let trimmed = path_or_url.trim_start_matches('/');
            format!("{}/{trimmed}", self.base_url)
        }
    }

    /// Sends an authenticated request, transparently handling `401` token
    /// refresh (once) and `429`/`503` `Retry-After` throttling.
    pub async fn send(
        &self,
        method: Method,
        path_or_url: &str,
        body: Option<Vec<u8>>,
        content_type: Option<&str>,
    ) -> Result<reqwest::Response, GraphError> {
        let url = self.resolve_url(path_or_url);
        let mut token = self.token_source.access_token().await?;
        let mut refreshed = false;
        let mut throttle_attempt = 0usize;

        loop {
            let mut req = self.http.request(method.clone(), &url).bearer_auth(&token);
            if let Some(ct) = content_type {
                req = req.header(reqwest::header::CONTENT_TYPE, ct);
            }
            if let Some(ref bytes) = body {
                req = req.body(bytes.clone());
            }

            let resp = req.send().await.map_err(map_reqwest_error)?;
            let status = resp.status();

            if status == StatusCode::UNAUTHORIZED && !refreshed {
                refreshed = true;
                token = self.token_source.force_refresh().await?;
                continue;
            }

            if (status == StatusCode::TOO_MANY_REQUESTS
                || status == StatusCode::SERVICE_UNAVAILABLE)
                && throttle_attempt < MAX_THROTTLE_RETRIES
            {
                let delay = parse_retry_after(resp.headers()).unwrap_or_else(|| {
                    self.default_retry_delay * (1u32 << throttle_attempt as u32)
                });
                throttle_attempt += 1;
                tokio::time::sleep(delay).await;
                continue;
            }

            if status == StatusCode::TOO_MANY_REQUESTS || status == StatusCode::SERVICE_UNAVAILABLE
            {
                return Err(GraphError::Throttled);
            }

            if !status.is_success() {
                let text = resp.text().await.unwrap_or_default();
                return Err(map_graph_error(status, &text));
            }

            return Ok(resp);
        }
    }

    /// Performs an authenticated `GET` and deserializes the JSON body.
    pub async fn get_json<T: DeserializeOwned>(&self, path_or_url: &str) -> Result<T, GraphError> {
        let resp = self.send(Method::GET, path_or_url, None, None).await?;
        let status = resp.status();
        let text = resp.text().await.map_err(map_reqwest_error)?;
        serde_json::from_str::<T>(&text).map_err(|e| GraphError::Http {
            status: status.as_u16(),
            message: format!("Invalid JSON from Graph: {e}"),
        })
    }

    /// Performs a paged `GET`, following `@odata.nextLink` across every page.
    pub async fn get_paged<T: DeserializeOwned>(&self, path: &str) -> Result<Vec<T>, GraphError> {
        let mut items = Vec::new();
        let mut next: Option<String> = Some(path.to_string());
        while let Some(url) = next {
            let page: PagedResponse<T> = self.get_json(&url).await?;
            items.extend(page.value);
            next = page.next_link;
        }
        Ok(items)
    }
}

fn parse_retry_after(headers: &reqwest::header::HeaderMap) -> Option<Duration> {
    let raw = headers.get(reqwest::header::RETRY_AFTER)?.to_str().ok()?;
    let secs = raw.trim().parse::<u64>().ok()?;
    Some(Duration::from_secs(secs.min(MAX_RETRY_AFTER_SECS)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use wiremock::matchers::{bearer_token, method, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    struct FakeTokenSource {
        token: parking_lot::Mutex<String>,
        refreshed_token: String,
        refresh_calls: AtomicUsize,
    }

    impl FakeTokenSource {
        fn new(initial: &str, refreshed: &str) -> Self {
            Self {
                token: parking_lot::Mutex::new(initial.to_string()),
                refreshed_token: refreshed.to_string(),
                refresh_calls: AtomicUsize::new(0),
            }
        }
    }

    impl TokenSource for FakeTokenSource {
        fn access_token(&self) -> BoxFuture<'_, Result<String, GraphError>> {
            let tok = self.token.lock().clone();
            Box::pin(async move { Ok(tok) })
        }

        fn force_refresh(&self) -> BoxFuture<'_, Result<String, GraphError>> {
            self.refresh_calls.fetch_add(1, Ordering::SeqCst);
            let mut guard = self.token.lock();
            *guard = self.refreshed_token.clone();
            let tok = guard.clone();
            Box::pin(async move { Ok(tok) })
        }
    }

    #[derive(Debug, Deserialize, PartialEq, Eq)]
    struct Item {
        id: String,
    }

    #[tokio::test]
    async fn graph_client_follows_odata_next_link_across_pages() {
        let server = MockServer::start().await;
        let next_url = format!("{}/items?page=2", server.uri());

        Mock::given(method("GET"))
            .and(path("/items"))
            .and(bearer_token("tok1"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "value": [{"id": "1"}, {"id": "2"}],
                "@odata.nextLink": next_url
            })))
            .up_to_n_times(1)
            .expect(1)
            .mount(&server)
            .await;

        Mock::given(method("GET"))
            .and(path("/items"))
            .and(wiremock::matchers::query_param("page", "2"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "value": [{"id": "3"}]
            })))
            .expect(1)
            .mount(&server)
            .await;

        let tokens = Arc::new(FakeTokenSource::new("tok1", "tok2"));
        let client = GraphClient::with_base_url(tokens, server.uri());
        let items: Vec<Item> = client.get_paged("/items").await.unwrap();
        assert_eq!(
            items,
            vec![
                Item { id: "1".into() },
                Item { id: "2".into() },
                Item { id: "3".into() },
            ]
        );
    }

    #[tokio::test]
    async fn graph_client_retries_once_on_401_after_refreshing_token() {
        let server = MockServer::start().await;

        Mock::given(method("GET"))
            .and(path("/me/drive"))
            .and(bearer_token("expired"))
            .respond_with(ResponseTemplate::new(401))
            .mount(&server)
            .await;

        Mock::given(method("GET"))
            .and(path("/me/drive"))
            .and(bearer_token("fresh"))
            .respond_with(
                ResponseTemplate::new(200).set_body_json(serde_json::json!({"id": "drive-1"})),
            )
            .mount(&server)
            .await;

        let tokens = Arc::new(FakeTokenSource::new("expired", "fresh"));
        let client = GraphClient::with_base_url(tokens.clone(), server.uri());
        let drive: Item = client.get_json("/me/drive").await.unwrap();
        assert_eq!(
            drive,
            Item {
                id: "drive-1".into()
            }
        );
        assert_eq!(tokens.refresh_calls.load(Ordering::SeqCst), 1);
    }

    #[tokio::test]
    async fn graph_client_respects_retry_after_on_429() {
        let server = MockServer::start().await;
        let attempts = Arc::new(AtomicUsize::new(0));
        let attempts_clone = attempts.clone();

        Mock::given(method("GET"))
            .and(path("/throttled"))
            .respond_with(move |_req: &wiremock::Request| {
                let n = attempts_clone.fetch_add(1, Ordering::SeqCst);
                if n == 0 {
                    ResponseTemplate::new(429).insert_header("Retry-After", "0")
                } else {
                    ResponseTemplate::new(200).set_body_json(serde_json::json!({"id": "ok"}))
                }
            })
            .mount(&server)
            .await;

        let tokens = Arc::new(FakeTokenSource::new("tok", "tok"));
        let client = GraphClient::with_base_url(tokens, server.uri())
            .with_retry_delay(Duration::from_millis(1));
        let res: Item = client.get_json("/throttled").await.unwrap();
        assert_eq!(res, Item { id: "ok".into() });
        assert_eq!(attempts.load(Ordering::SeqCst), 2);
    }

    #[test]
    fn pkce_pair_and_authorize_url_are_well_formed() {
        let pkce = PkcePair::generate();
        assert!(pkce.verifier.len() >= 43);
        assert_ne!(pkce.verifier, pkce.challenge);
        let url = build_authorize_url(
            DEFAULT_AUTHORITY,
            "client-123",
            "http://127.0.0.1:43210/callback",
            SIGN_IN_SCOPES,
            "state-xyz",
            &pkce.challenge,
            Some("user@example.com"),
        );
        assert!(url.contains("client_id=client%2D123"));
        assert!(url.contains("scope=openid%20offline%5Faccess"));
        assert!(url.contains("code_challenge_method=S256"));
        assert!(url.contains("login_hint=user%40example%2Ecom"));
    }

    #[test]
    fn parses_id_token_claims_from_jwt_payload() {
        let payload = URL_SAFE_NO_PAD.encode(
            r#"{"name":"Eric Soltys","preferred_username":"eric@example.com","oid":"abc"}"#,
        );
        let jwt = format!("header.{payload}.sig");
        let claims = parse_id_token_claims(&jwt).expect("claims");
        assert_eq!(claims.name.as_deref(), Some("Eric Soltys"));
        assert_eq!(
            claims.preferred_username.as_deref(),
            Some("eric@example.com")
        );
        assert_eq!(claims.oid.as_deref(), Some("abc"));
    }

    #[test]
    fn maps_entra_and_graph_errors_to_plain_categories() {
        assert_eq!(
            map_entra_error(
                StatusCode::BAD_REQUEST,
                r#"{"error":"access_denied","error_description":"User cancelled"}"#
            ),
            GraphError::ConsentDeclined
        );
        assert!(matches!(
            map_entra_error(
                StatusCode::BAD_REQUEST,
                r#"{"error":"unauthorized_client","error_codes":[53003],"error_description":"Blocked"}"#
            ),
            GraphError::OrgBlocked(_)
        ));
        assert_eq!(
            map_graph_error(
                StatusCode::NOT_FOUND,
                r#"{"error":{"code":"itemNotFound","message":"The OneDrive for this user was not found"}}"#
            ),
            GraphError::NoOneDrive
        );
    }
}
