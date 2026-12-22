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

use crate::http::client_builder;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use percent_encoding::{utf8_percent_encode, NON_ALPHANUMERIC};
use rand::Rng;
use reqwest::{Method, StatusCode};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

pub const DEFAULT_AUTHORITY: &str = "https://login.microsoftonline.com/consumers/oauth2/v2.0";
pub const DEFAULT_GRAPH_BASE_URL: &str = "https://graph.microsoft.com/v1.0";
pub const SIGN_IN_SCOPES: &[&str] = &["openid", "offline_access"];
pub const APP_FOLDER_SCOPE: &str = "Files.ReadWrite.AppFolder";
/// Read access to the user's own files, asked for when a OneDrive music source
/// is first added (#2824).
pub const FILES_READ_SCOPE: &str = "Files.Read";
/// 5 MiB — an exact multiple of Graph's 320 KiB upload chunk alignment.
pub const DEFAULT_UPLOAD_CHUNK_SIZE: usize = 5 * 1024 * 1024;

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

    /// Called when a request still returns `401 Unauthorized` after
    /// `force_refresh`, indicating the session is no longer valid.
    fn on_auth_expired(&self) -> BoxFuture<'_, ()> {
        Box::pin(async {})
    }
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
    /// A saved delta link is no longer valid (`410 Gone`): the caller must
    /// enumerate the drive again from scratch and reconcile.
    ResyncRequired,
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
            Self::ResyncRequired => write!(f, "OneDrive change tracking must start over"),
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

/// The canonical spelling of a drive id: lowercase. Graph returns the same
/// hex drive id in different letter case to different clients, and the id is
/// embedded in song locations and in portable smart-playlist tokens, so every
/// store and comparison must use one spelling (#2964). Item ids are NOT
/// normalised: they embed an uppercase drive id and their case is significant.
pub fn normalize_drive_id(drive_id: &str) -> String {
    drive_id.to_lowercase()
}

/// Percent-encodes one URL path segment (drive and item ids may contain `!`).
fn encode_segment(segment: &str) -> String {
    utf8_percent_encode(segment, NON_ALPHANUMERIC).to_string()
}

fn map_reqwest_error(err: reqwest::Error) -> GraphError {
    if err.is_timeout() {
        GraphError::Http {
            status: 408,
            message: "Request to OneDrive timed out. Try again.".to_string(),
        }
    } else if err.is_connect() {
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

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct DriveItem {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub size: u64,
    #[serde(default)]
    pub last_modified_date_time: Option<String>,
    #[serde(default)]
    pub folder: Option<serde_json::Value>,
    #[serde(default)]
    pub file: Option<serde_json::Value>,
}

/// Where a drive item sits: its parent folder's id and its drive.
#[derive(Debug, Clone, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ParentReference {
    #[serde(default)]
    pub id: Option<String>,
    #[serde(default)]
    pub drive_id: Option<String>,
}

/// One entry of a drive delta feed: the item's latest state, not each change.
/// Graph omits some fields depending on the account type and operation (`name`
/// and `cTag` on deletions, `cTag` on OneDrive for Business modifications), so
/// all but `id` are optional.
#[derive(Debug, Clone, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct DeltaItem {
    pub id: String,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub size: Option<u64>,
    #[serde(default)]
    pub c_tag: Option<String>,
    #[serde(default)]
    pub e_tag: Option<String>,
    #[serde(default)]
    pub folder: Option<serde_json::Value>,
    #[serde(default)]
    pub file: Option<serde_json::Value>,
    #[serde(default)]
    pub deleted: Option<serde_json::Value>,
    #[serde(default)]
    pub root: Option<serde_json::Value>,
    #[serde(default)]
    pub parent_reference: Option<ParentReference>,
}

impl DeltaItem {
    /// The content version: `cTag` where Graph sends it, else `eTag` (which also
    /// changes on a rename, costing at most one extra tag read).
    pub fn content_version(&self) -> Option<&str> {
        self.c_tag.as_deref().or(self.e_tag.as_deref())
    }
}

/// Every change since a delta link (or the whole drive, without one), plus the
/// delta link to save for the next call.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DeltaChanges {
    pub items: Vec<DeltaItem>,
    pub delta_link: String,
}

#[derive(Debug, Deserialize)]
struct DeltaPage {
    #[serde(default)]
    value: Vec<DeltaItem>,
    #[serde(rename = "@odata.nextLink", default)]
    next_link: Option<String>,
    #[serde(rename = "@odata.deltaLink", default)]
    delta_link: Option<String>,
}

/// A folder in the user's drive, for the music-source folder picker.
#[derive(Debug, Clone, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct DriveFolder {
    pub id: String,
    pub name: String,
    /// Number of direct children (files and folders), when Graph reports it.
    #[serde(default)]
    pub child_count: u64,
}

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct UploadSession {
    pub upload_url: String,
    #[serde(default)]
    pub expiration_date_time: Option<String>,
    #[serde(default)]
    pub next_expected_ranges: Vec<String>,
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
    pub fn new(token_source: Arc<dyn TokenSource>, user_agent: &str) -> Self {
        Self::with_base_url(token_source, DEFAULT_GRAPH_BASE_URL, user_agent)
    }

    pub fn with_base_url(
        token_source: Arc<dyn TokenSource>,
        base_url: impl Into<String>,
        user_agent: &str,
    ) -> Self {
        let http = client_builder(user_agent)
            .connect_timeout(Duration::from_secs(15))
            .timeout(Duration::from_secs(60))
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

    fn throttle_backoff(
        &self,
        status: StatusCode,
        headers: &reqwest::header::HeaderMap,
        attempt: &mut usize,
    ) -> Result<Option<Duration>, GraphError> {
        if status != StatusCode::TOO_MANY_REQUESTS && status != StatusCode::SERVICE_UNAVAILABLE {
            return Ok(None);
        }
        if *attempt >= MAX_THROTTLE_RETRIES {
            return Err(GraphError::Throttled);
        }
        let delay = parse_retry_after(headers)
            .unwrap_or_else(|| self.default_retry_delay * (1u32 << *attempt as u32));
        *attempt += 1;
        Ok(Some(delay))
    }

    async fn send_with_headers(
        &self,
        method: Method,
        path_or_url: &str,
        body: Option<Vec<u8>>,
        content_type: Option<&str>,
        range: Option<&str>,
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
            if let Some(r) = range {
                req = req.header(reqwest::header::RANGE, r);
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

            if let Some(delay) =
                self.throttle_backoff(status, resp.headers(), &mut throttle_attempt)?
            {
                tokio::time::sleep(delay).await;
                continue;
            }

            if !status.is_success() {
                if status == StatusCode::UNAUTHORIZED {
                    self.token_source.on_auth_expired().await;
                }
                let text = resp.text().await.unwrap_or_default();
                return Err(map_graph_error(status, &text));
            }

            return Ok(resp);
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
        self.send_with_headers(method, path_or_url, body, content_type, None)
            .await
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

    /// Every change to the signed-in user's drive since `delta_link`, or the
    /// whole drive's current state when `delta_link` is `None`, following every
    /// page. Items are tracked by id: delta responses carry no folder paths.
    /// An expired link yields [`GraphError::ResyncRequired`].
    pub async fn drive_delta(&self, delta_link: Option<&str>) -> Result<DeltaChanges, GraphError> {
        const INITIAL: &str = "/me/drive/root/delta?$select=id,name,size,cTag,eTag,folder,file,deleted,root,parentReference";
        let mut next = delta_link.unwrap_or(INITIAL).to_string();
        let mut items = Vec::new();
        loop {
            let page: DeltaPage = match self.get_json(&next).await {
                Ok(page) => page,
                Err(GraphError::Http { status: 410, .. }) => {
                    return Err(GraphError::ResyncRequired)
                }
                Err(err) => return Err(err),
            };
            items.extend(page.value);
            match (page.next_link, page.delta_link) {
                (Some(link), _) => next = link,
                (None, Some(delta_link)) => return Ok(DeltaChanges { items, delta_link }),
                (None, None) => {
                    return Err(GraphError::Http {
                        status: 200,
                        message: "Delta response carried neither a next nor a delta link".into(),
                    })
                }
            }
        }
    }

    /// The id of the signed-in user's own drive.
    pub async fn my_drive_id(&self) -> Result<String, GraphError> {
        #[derive(Deserialize)]
        struct Drive {
            id: String,
        }
        let id = self.get_json::<Drive>("/me/drive?$select=id").await?.id;
        Ok(normalize_drive_id(&id))
    }

    /// A short-lived, pre-authenticated URL for a file's content. It acts as a
    /// credential: never store or log it.
    pub async fn download_url(&self, drive_id: &str, item_id: &str) -> Result<String, GraphError> {
        #[derive(Deserialize)]
        struct WithUrl {
            #[serde(rename = "@microsoft.graph.downloadUrl", default)]
            download_url: Option<String>,
        }
        let item = format!(
            "/drives/{}/items/{}",
            encode_segment(drive_id),
            encode_segment(item_id)
        );
        // Graph includes the link by default, but some accounts drop it when
        // it is `$select`ed, so ask for the whole item if the narrow request
        // comes back without one.
        for path in [
            format!("{item}?$select=id,@microsoft.graph.downloadUrl"),
            item,
        ] {
            if let Some(url) = self.get_json::<WithUrl>(&path).await?.download_url {
                return Ok(url);
            }
        }
        Err(GraphError::Http {
            status: 404,
            message: "OneDrive returned no download link for this file".into(),
        })
    }

    /// The folders directly inside `folder_id` of the user's drive, or inside the
    /// drive root when `folder_id` is `None`, sorted by name.
    pub async fn list_child_folders(
        &self,
        folder_id: Option<&str>,
    ) -> Result<Vec<DriveFolder>, GraphError> {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Child {
            id: String,
            name: String,
            #[serde(default)]
            folder: Option<FolderFacet>,
        }
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct FolderFacet {
            #[serde(default)]
            child_count: u64,
        }
        let base = match folder_id {
            Some(id) => format!("/me/drive/items/{}/children", encode_segment(id)),
            None => "/me/drive/root/children".to_string(),
        };
        let path = format!("{base}?$select=id,name,folder&$top=200");
        let mut folders: Vec<DriveFolder> = self
            .get_paged::<Child>(&path)
            .await?
            .into_iter()
            .filter_map(|c| {
                c.folder.map(|f| DriveFolder {
                    id: c.id,
                    name: c.name,
                    child_count: f.child_count,
                })
            })
            .collect();
        folders.sort_by_key(|f| f.name.to_lowercase());
        Ok(folders)
    }

    /// Lists children of a folder under the app's OneDrive AppFolder
    /// (`special/approot`). Returns an empty list if the folder does not exist yet.
    pub async fn list_approot_children(
        &self,
        folder_path: &str,
    ) -> Result<Vec<DriveItem>, GraphError> {
        let trimmed = folder_path.trim_matches('/');
        let path = if trimmed.is_empty() {
            "/me/drive/special/approot/children".to_string()
        } else {
            format!("/me/drive/special/approot:/{trimmed}:/children")
        };
        match self.get_paged::<DriveItem>(&path).await {
            Ok(items) => Ok(items),
            Err(GraphError::Http { status: 404, .. }) => Ok(Vec::new()),
            Err(err) => Err(err),
        }
    }

    /// Downloads the full content of a drive item by ID.
    pub async fn download_item(&self, item_id: &str) -> Result<Vec<u8>, GraphError> {
        self.download_item_with_progress(item_id, |_, _| {}).await
    }

    /// Downloads the full content of a drive item by ID, reporting
    /// `(downloaded_bytes, total_bytes)` as chunks arrive (`total_bytes` is 0
    /// when `Content-Length` is omitted).
    pub async fn download_item_with_progress(
        &self,
        item_id: &str,
        mut on_progress: impl FnMut(u64, u64),
    ) -> Result<Vec<u8>, GraphError> {
        let path = format!("/me/drive/items/{item_id}/content");
        let mut resp = self.send(Method::GET, &path, None, None).await?;
        let total = resp.content_length().unwrap_or(0);
        let mut out = Vec::with_capacity(total as usize);
        on_progress(0, total);
        while let Some(chunk) = resp.chunk().await.map_err(map_reqwest_error)? {
            out.extend_from_slice(&chunk);
            on_progress(out.len() as u64, total);
        }
        Ok(out)
    }

    /// Downloads a byte range (`bytes=start-end_inclusive`) of a drive item.
    /// Useful for reading a small header without downloading the full file.
    pub async fn download_item_range(
        &self,
        item_id: &str,
        start: u64,
        end_inclusive: u64,
    ) -> Result<Vec<u8>, GraphError> {
        let path = format!("/me/drive/items/{item_id}/content");
        let range = format!("bytes={start}-{end_inclusive}");
        let resp = self
            .send_with_headers(Method::GET, &path, None, None, Some(&range))
            .await?;
        let bytes = resp.bytes().await.map_err(map_reqwest_error)?;
        Ok(bytes.to_vec())
    }

    /// Deletes a drive item by ID. Missing items (`404`) succeed idempotently.
    pub async fn delete_item(&self, item_id: &str) -> Result<(), GraphError> {
        let path = format!("/me/drive/items/{item_id}");
        match self.send(Method::DELETE, &path, None, None).await {
            Ok(_) | Err(GraphError::Http { status: 404, .. }) => Ok(()),
            Err(err) => Err(err),
        }
    }

    /// Uploads `data` to `item_path` under `special/approot`, using single-request
    /// `PUT .../content` for payloads up to 4 MiB and a resumable upload session
    /// for larger payloads.
    pub async fn upload_approot_bytes(
        &self,
        item_path: &str,
        data: &[u8],
    ) -> Result<DriveItem, GraphError> {
        const SIMPLE_UPLOAD_LIMIT: usize = 4 * 1024 * 1024;
        if data.is_empty() {
            return Err(GraphError::Http {
                status: 400,
                message: "Cannot upload an empty payload".to_string(),
            });
        }
        if data.len() > SIMPLE_UPLOAD_LIMIT {
            return self
                .upload_resumable(
                    item_path,
                    data,
                    None,
                    DEFAULT_UPLOAD_CHUNK_SIZE,
                    |_| {},
                    |_, _| {},
                )
                .await;
        }
        let trimmed = item_path.trim_matches('/');
        let path = format!("/me/drive/special/approot:/{trimmed}:/content");
        let resp = self
            .send(
                Method::PUT,
                &path,
                Some(data.to_vec()),
                Some("application/octet-stream"),
            )
            .await?;
        let status = resp.status();
        let text = resp.text().await.map_err(map_reqwest_error)?;
        serde_json::from_str::<DriveItem>(&text).map_err(|e| GraphError::Http {
            status: status.as_u16(),
            message: format!("Invalid DriveItem JSON: {e}"),
        })
    }

    /// Creates a resumable upload session for `item_path` under `special/approot`.
    pub async fn create_upload_session(
        &self,
        item_path: &str,
    ) -> Result<UploadSession, GraphError> {
        let trimmed = item_path.trim_matches('/');
        let path = format!("/me/drive/special/approot:/{trimmed}:/createUploadSession");
        let body = serde_json::to_vec(&serde_json::json!({
            "item": {
                "@microsoft.graph.conflictBehavior": "replace"
            }
        }))
        .map_err(|e| GraphError::Http {
            status: 0,
            message: format!("Failed to serialize upload session body: {e}"),
        })?;
        let resp = self
            .send(Method::POST, &path, Some(body), Some("application/json"))
            .await?;
        let status = resp.status();
        let text = resp.text().await.map_err(map_reqwest_error)?;
        serde_json::from_str::<UploadSession>(&text).map_err(|e| GraphError::Http {
            status: status.as_u16(),
            message: format!("Invalid upload session JSON: {e}"),
        })
    }

    /// Queries an existing pre-authenticated upload session URL. Returns
    /// `Ok(None)` if the session has expired or been cancelled (`404`/`410`).
    pub async fn get_upload_session(
        &self,
        upload_url: &str,
    ) -> Result<Option<UploadSession>, GraphError> {
        let resp = self
            .http
            .get(upload_url)
            .send()
            .await
            .map_err(map_reqwest_error)?;
        let status = resp.status();
        if status == StatusCode::NOT_FOUND || status == StatusCode::GONE {
            return Ok(None);
        }
        let text = resp.text().await.map_err(map_reqwest_error)?;
        if !status.is_success() {
            return Err(map_graph_error(status, &text));
        }
        let session =
            serde_json::from_str::<UploadSession>(&text).map_err(|e| GraphError::Http {
                status: status.as_u16(),
                message: format!("Invalid upload session JSON: {e}"),
            })?;
        Ok(Some(session))
    }

    /// Uploads one byte range to a pre-authenticated Graph `uploadUrl`.
    /// Returns `Ok(Some(DriveItem))` when the final chunk completes the file,
    /// or `Ok(None)` when the chunk was accepted (`202 Accepted`).
    pub async fn upload_chunk(
        &self,
        upload_url: &str,
        chunk: &[u8],
        start: u64,
        total_len: u64,
    ) -> Result<Option<DriveItem>, GraphError> {
        let end = start + chunk.len() as u64 - 1;
        let content_range = format!("bytes {start}-{end}/{total_len}");
        let mut throttle_attempt = 0usize;

        loop {
            let resp = self
                .http
                .put(upload_url)
                .header(reqwest::header::CONTENT_LENGTH, chunk.len())
                .header(reqwest::header::CONTENT_RANGE, &content_range)
                .body(chunk.to_vec())
                .send()
                .await
                .map_err(map_reqwest_error)?;
            let status = resp.status();

            if let Some(delay) =
                self.throttle_backoff(status, resp.headers(), &mut throttle_attempt)?
            {
                tokio::time::sleep(delay).await;
                continue;
            }

            if status == StatusCode::ACCEPTED {
                return Ok(None);
            }

            let text = resp.text().await.unwrap_or_default();
            if status.is_success() {
                let item =
                    serde_json::from_str::<DriveItem>(&text).map_err(|e| GraphError::Http {
                        status: status.as_u16(),
                        message: format!("Invalid DriveItem JSON: {e}"),
                    })?;
                return Ok(Some(item));
            }

            return Err(map_graph_error(status, &text));
        }
    }

    /// Uploads `data` to `item_path` under `special/approot` using a Graph
    /// resumable upload session. If `existing_upload_url` is provided and still
    /// active, resumes from its `nextExpectedRanges`; otherwise creates a new
    /// session and notifies `on_session` so callers can persist the URL.
    pub async fn upload_resumable(
        &self,
        item_path: &str,
        data: &[u8],
        existing_upload_url: Option<&str>,
        chunk_size: usize,
        mut on_session: impl FnMut(&str),
        mut on_progress: impl FnMut(u64, u64),
    ) -> Result<DriveItem, GraphError> {
        if data.is_empty() {
            return Err(GraphError::Http {
                status: 400,
                message: "Cannot upload an empty payload".to_string(),
            });
        }
        let chunk_size = chunk_size.max(1);
        let total_len = data.len() as u64;

        let resumed = match existing_upload_url {
            Some(url) => self.get_upload_session(url).await?.map(|session| {
                let start = parse_next_expected_offset(&session.next_expected_ranges)
                    .min(data.len() as u64);
                (url.to_string(), start as usize)
            }),
            None => None,
        };
        let (upload_url, mut offset) = match resumed {
            Some(pair) => pair,
            None => {
                let session = self.create_upload_session(item_path).await?;
                on_session(&session.upload_url);
                (session.upload_url, 0)
            }
        };

        on_progress(offset as u64, total_len);
        while offset < data.len() {
            let end = (offset + chunk_size).min(data.len());
            let chunk = &data[offset..end];
            if let Some(item) = self
                .upload_chunk(&upload_url, chunk, offset as u64, total_len)
                .await?
            {
                on_progress(total_len, total_len);
                return Ok(item);
            }
            offset = end;
            on_progress(offset as u64, total_len);
        }

        Err(GraphError::Http {
            status: 500,
            message: "Upload session ended without returning DriveItem".to_string(),
        })
    }
}

fn parse_next_expected_offset(ranges: &[String]) -> u64 {
    let Some(first) = ranges.first() else {
        return 0;
    };
    let start_str = first.split('-').next().unwrap_or("");
    start_str.trim().parse::<u64>().unwrap_or(0)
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

    #[test]
    fn drive_ids_normalise_to_lowercase_and_item_ids_are_left_alone() {
        assert_eq!(normalize_drive_id("751D3EDCABF3CC34"), "751d3edcabf3cc34");
        assert_eq!(normalize_drive_id("751d3edcabf3cc34"), "751d3edcabf3cc34");
    }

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

    fn client_for(server: &MockServer) -> GraphClient {
        GraphClient::with_base_url(
            Arc::new(FakeTokenSource::new("tok", "tok")),
            server.uri(),
            "Test/1.0",
        )
    }

    #[tokio::test]
    async fn drive_delta_follows_pages_and_returns_the_delta_link() {
        let server = MockServer::start().await;
        let page2 = format!("{}/page2", server.uri());
        let delta_link = format!("{}/me/drive/root/delta?token=abc", server.uri());
        Mock::given(method("GET"))
            .and(path("/me/drive/root/delta"))
            .and(wiremock::matchers::header("user-agent", "Test/1.0"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "value": [{"id": "f1", "name": "Music", "folder": {}, "parentReference": {"id": "root"}}],
                "@odata.nextLink": page2
            })))
            .mount(&server)
            .await;
        Mock::given(method("GET"))
            .and(path("/page2"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "value": [
                    {"id": "a1", "name": "a.mp3", "size": 9, "cTag": "c1", "file": {}, "parentReference": {"id": "f1", "driveId": "d1"}},
                    {"id": "gone", "deleted": {}}
                ],
                "@odata.deltaLink": delta_link
            })))
            .mount(&server)
            .await;

        let changes = client_for(&server).drive_delta(None).await.unwrap();
        assert_eq!(changes.delta_link, delta_link);
        let ids: Vec<&str> = changes.items.iter().map(|i| i.id.as_str()).collect();
        assert_eq!(ids, ["f1", "a1", "gone"]);
        assert_eq!(changes.items[1].content_version(), Some("c1"));
        assert!(changes.items[2].deleted.is_some());
        assert!(changes.items[2].name.is_none());
    }

    #[tokio::test]
    async fn drive_delta_maps_gone_to_resync_required() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/expired"))
            .respond_with(ResponseTemplate::new(410).set_body_json(serde_json::json!({
                "error": {"code": "resyncRequired", "message": "Resync required"}
            })))
            .mount(&server)
            .await;
        let link = format!("{}/expired", server.uri());
        assert_eq!(
            client_for(&server).drive_delta(Some(&link)).await,
            Err(GraphError::ResyncRequired)
        );
    }

    #[tokio::test]
    async fn download_url_reads_the_annotation() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/drives/d1/items/i%211"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "id": "i!1",
                "@microsoft.graph.downloadUrl": "https://cdn.example/file?sig=x"
            })))
            .mount(&server)
            .await;
        assert_eq!(
            client_for(&server).download_url("d1", "i!1").await.unwrap(),
            "https://cdn.example/file?sig=x"
        );
    }

    #[tokio::test]
    async fn download_url_asks_for_the_whole_item_when_select_drops_the_link() {
        use wiremock::matchers::query_param_is_missing;
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/drives/d1/items/i%211"))
            .and(query_param_is_missing("$select"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "id": "i!1",
                "@microsoft.graph.downloadUrl": "https://cdn.example/whole?sig=y"
            })))
            .mount(&server)
            .await;
        Mock::given(method("GET"))
            .and(path("/drives/d1/items/i%211"))
            .respond_with(
                ResponseTemplate::new(200).set_body_json(serde_json::json!({"id": "i!1"})),
            )
            .mount(&server)
            .await;
        assert_eq!(
            client_for(&server).download_url("d1", "i!1").await.unwrap(),
            "https://cdn.example/whole?sig=y"
        );
    }

    #[tokio::test]
    async fn list_child_folders_keeps_folders_only_sorted_by_name() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/me/drive/root/children"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "value": [
                    {"id": "2", "name": "rock", "folder": {"childCount": 3}},
                    {"id": "3", "name": "notes.txt", "file": {}},
                    {"id": "1", "name": "Jazz", "folder": {"childCount": 0}}
                ]
            })))
            .mount(&server)
            .await;
        let folders = client_for(&server).list_child_folders(None).await.unwrap();
        let names: Vec<&str> = folders.iter().map(|f| f.name.as_str()).collect();
        assert_eq!(names, ["Jazz", "rock"]);
        assert_eq!(folders[1].child_count, 3);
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
        let client = GraphClient::with_base_url(tokens, server.uri(), "Test/1.0");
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
        let client = GraphClient::with_base_url(tokens.clone(), server.uri(), "Test/1.0");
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
        let client = GraphClient::with_base_url(tokens, server.uri(), "Test/1.0")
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

    #[tokio::test]
    async fn upload_resumable_uploads_in_chunks_and_resumes_interrupted_session() {
        use wiremock::matchers::header;

        let server = MockServer::start().await;
        let upload_url = format!("{}/upload-session/abc", server.uri());

        // Fresh session creation
        Mock::given(method("POST"))
            .and(path(
                "/me/drive/special/approot:/backups/test.lbak:/createUploadSession",
            ))
            .and(bearer_token("tok"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "uploadUrl": upload_url,
                "nextExpectedRanges": ["0-"]
            })))
            .mount(&server)
            .await;

        // Chunk 1: bytes 0-3/8 -> 202 Accepted
        Mock::given(method("PUT"))
            .and(path("/upload-session/abc"))
            .and(header("Content-Range", "bytes 0-3/8"))
            .respond_with(ResponseTemplate::new(202))
            .mount(&server)
            .await;

        // Chunk 2: bytes 4-7/8 -> 201 Created with DriveItem
        Mock::given(method("PUT"))
            .and(path("/upload-session/abc"))
            .and(header("Content-Range", "bytes 4-7/8"))
            .respond_with(ResponseTemplate::new(201).set_body_json(serde_json::json!({
                "id": "item-1",
                "name": "test.lbak",
                "size": 8
            })))
            .mount(&server)
            .await;

        let client = GraphClient::with_base_url(
            Arc::new(FakeTokenSource::new("tok", "tok2")),
            server.uri(),
            "Test/1.0",
        );
        let mut recorded_session = String::new();
        let item = client
            .upload_resumable(
                "backups/test.lbak",
                b"12345678",
                None,
                4,
                |url| {
                    recorded_session = url.to_string();
                },
                |_, _| {},
            )
            .await
            .expect("upload succeeds");
        assert_eq!(recorded_session, upload_url);
        assert_eq!(item.id, "item-1");

        // Now simulate resuming an interrupted upload at offset 4:
        // GET upload_url returns nextExpectedRanges: ["4-7"], so chunk 1 is NOT re-sent.
        let resume_url = format!("{}/upload-session/resume", server.uri());
        Mock::given(method("GET"))
            .and(path("/upload-session/resume"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "uploadUrl": resume_url,
                "nextExpectedRanges": ["4-7"]
            })))
            .mount(&server)
            .await;
        Mock::given(method("PUT"))
            .and(path("/upload-session/resume"))
            .and(header("Content-Range", "bytes 4-7/8"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "id": "item-2",
                "name": "test.lbak",
                "size": 8
            })))
            .mount(&server)
            .await;

        let resumed = client
            .upload_resumable(
                "backups/test.lbak",
                b"12345678",
                Some(&resume_url),
                4,
                |_| panic!("should reuse active session"),
                |_, _| {},
            )
            .await
            .expect("resume succeeds");
        assert_eq!(resumed.id, "item-2");
    }

    #[tokio::test]
    async fn list_approot_and_delete_treat_404_as_empty_and_idempotent() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/me/drive/special/approot:/backups:/children"))
            .respond_with(ResponseTemplate::new(404))
            .mount(&server)
            .await;
        Mock::given(method("DELETE"))
            .and(path("/me/drive/items/missing-id"))
            .respond_with(ResponseTemplate::new(404))
            .mount(&server)
            .await;

        let client = GraphClient::with_base_url(
            Arc::new(FakeTokenSource::new("tok", "tok2")),
            server.uri(),
            "Test/1.0",
        );
        assert!(client
            .list_approot_children("backups")
            .await
            .expect("empty")
            .is_empty());
        client
            .delete_item("missing-id")
            .await
            .expect("404 delete is idempotent");
    }
}
