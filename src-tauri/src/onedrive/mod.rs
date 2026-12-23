//! Microsoft OneDrive integration manager.
//!
//! Owns account sign-in (Windows WAM broker with PKCE loopback fallback),
//! incremental scope consent, OS credential store persistence, and the shared
//! `GraphClient` used by all OneDrive features.

mod auth_pkce;
#[cfg(windows)]
mod auth_wam;
pub mod backup;
pub mod music_source;
pub mod stream;
pub mod sync;
pub mod token_store;

use std::sync::{Arc, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

use luminous_remote::onedrive::{
    parse_id_token_claims, refresh_tokens, BoxFuture, GraphClient, GraphError, TokenResponse,
    TokenSource, DEFAULT_AUTHORITY, SIGN_IN_SCOPES,
};
use parking_lot::Mutex;
use serde::Serialize;
#[cfg(windows)]
use tauri::Manager;
use tauri::{AppHandle, Emitter};

use self::token_store::StoredTokens;

const REFRESH_MARGIN_SECS: u64 = 300;
const DEFAULT_CLIENT_ID: &str = "ae1c7b07-8b1b-4672-b769-ce742f72563a";

#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct OneDriveAccountStatus {
    pub signed_in: bool,
    pub display_name: Option<String>,
    pub email: Option<String>,
    pub granted_scopes: Vec<String>,
    pub client_configured: bool,
}

fn now_epoch() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn resolve_client_id() -> String {
    if let Ok(val) = std::env::var("LUMINOUS_ONEDRIVE_CLIENT_ID") {
        let trimmed = val.trim();
        if !trimmed.is_empty() {
            return trimmed.to_string();
        }
    }
    if let Some(val) = option_env!("LUMINOUS_ONEDRIVE_CLIENT_ID") {
        let trimmed = val.trim();
        if !trimmed.is_empty() {
            return trimmed.to_string();
        }
    }
    DEFAULT_CLIENT_ID.to_string()
}

struct OneDriveTokenSource {
    http: reqwest::Client,
    client_id: String,
    tokens: Arc<Mutex<Option<StoredTokens>>>,
    app: Arc<OnceLock<AppHandle>>,
    db: Arc<OnceLock<Arc<crate::db::Database>>>,
}

impl OneDriveTokenSource {
    fn expire_session(&self) {
        if self.tokens.lock().take().is_some() {
            token_store::clear();
            stream::forget_links();
            if let Some(app) = self.app.get() {
                let status = OneDriveAccountStatus {
                    signed_in: false,
                    display_name: None,
                    email: None,
                    granted_scopes: Vec::new(),
                    client_configured: !self.client_id.is_empty(),
                };
                let _ = app.emit("onedrive-state-changed", &status);
                let _ = app.emit("onedrive-auth-expired", ());
            }
        }
    }

    async fn refresh_locked(&self) -> Result<String, GraphError> {
        let res = self.try_refresh_locked().await;
        if matches!(res, Err(GraphError::AuthRequired)) {
            self.expire_session();
        }
        res
    }

    async fn try_refresh_locked(&self) -> Result<String, GraphError> {
        let current = self.tokens.lock().clone().ok_or(GraphError::AuthRequired)?;

        #[cfg(windows)]
        if current.via_wam {
            if let Some(ref account_id) = current.account_id {
                let client_id = self.client_id.clone();
                let account_id = account_id.clone();
                let owned_scopes: Vec<String> = if current.scopes.is_empty() {
                    SIGN_IN_SCOPES.iter().map(|s| (*s).to_string()).collect()
                } else {
                    current.scopes.clone()
                };
                let wam_res = tokio::task::spawn_blocking(move || {
                    let scope_refs: Vec<&str> = owned_scopes.iter().map(String::as_str).collect();
                    auth_wam::try_silent_token(&client_id, &account_id, &scope_refs)
                })
                .await
                .map_err(|_| GraphError::AuthRequired)?
                .map_err(|e| match e {
                    // Silent WAM has no prompt to cancel; treat cancellation as needing sign-in.
                    GraphError::ConsentDeclined => GraphError::AuthRequired,
                    other => other,
                })?;
                if let Some(wam) = wam_res {
                    let mut updated = current.clone();
                    updated.access_token = wam.access_token.clone();
                    updated.expires_at_epoch = now_epoch() + 3600;
                    let _ = token_store::save(&updated);
                    *self.tokens.lock() = Some(updated);
                    return Ok(wam.access_token);
                }
            }
        }

        let refresh_tok = current
            .refresh_token
            .as_deref()
            .ok_or(GraphError::AuthRequired)?;
        let resp = refresh_tokens(
            &self.http,
            DEFAULT_AUTHORITY,
            &self.client_id,
            refresh_tok,
            None,
        )
        .await
        .map_err(|e| match e {
            // Background refresh has no interactive prompt; access_denied means re-auth is needed.
            GraphError::ConsentDeclined => GraphError::AuthRequired,
            other => other,
        })?;
        let updated = merge_token_response(Some(&current), resp, false, None);
        let access = updated.access_token.clone();
        let _ = token_store::save(&updated);
        *self.tokens.lock() = Some(updated);
        Ok(access)
    }
}

impl OneDriveTokenSource {
    /// Every Graph request needs a token first, so refusing one here keeps all
    /// OneDrive features quiet while the master toggle is Offline.
    fn require_online(&self) -> Result<(), GraphError> {
        match self.db.get() {
            Some(db) if !crate::commands::context::is_online(db) => Err(GraphError::Offline),
            _ => Ok(()),
        }
    }
}

impl TokenSource for OneDriveTokenSource {
    fn access_token(&self) -> BoxFuture<'_, Result<String, GraphError>> {
        Box::pin(async move {
            self.require_online()?;
            let current = self.tokens.lock().clone().ok_or(GraphError::AuthRequired)?;
            if current.expires_at_epoch > now_epoch() + REFRESH_MARGIN_SECS {
                return Ok(current.access_token);
            }
            self.refresh_locked().await
        })
    }

    fn force_refresh(&self) -> BoxFuture<'_, Result<String, GraphError>> {
        Box::pin(async move {
            self.require_online()?;
            self.refresh_locked().await
        })
    }

    fn on_auth_expired(&self) -> BoxFuture<'_, ()> {
        Box::pin(async move {
            self.expire_session();
        })
    }
}

fn merge_token_response(
    existing: Option<&StoredTokens>,
    resp: TokenResponse,
    via_wam: bool,
    account_id: Option<String>,
) -> StoredTokens {
    let claims = resp.id_token.as_deref().and_then(parse_id_token_claims);
    let display_name = claims
        .as_ref()
        .and_then(|c| c.name.clone())
        .or_else(|| existing.and_then(|e| e.display_name.clone()));
    let email = claims
        .as_ref()
        .and_then(|c| c.email.clone().or_else(|| c.preferred_username.clone()))
        .or_else(|| existing.and_then(|e| e.email.clone()));
    let account_id = account_id
        .or_else(|| {
            claims
                .as_ref()
                .and_then(|c| c.oid.clone().or(c.sub.clone()))
        })
        .or_else(|| existing.and_then(|e| e.account_id.clone()));

    let mut scopes: Vec<String> = existing.map(|e| e.scopes.clone()).unwrap_or_default();
    if let Some(scope_str) = resp.scope {
        for s in scope_str.split_whitespace() {
            if !scopes
                .iter()
                .any(|existing_s| existing_s.eq_ignore_ascii_case(s))
            {
                scopes.push(s.to_string());
            }
        }
    }

    StoredTokens {
        access_token: resp.access_token,
        refresh_token: resp
            .refresh_token
            .or_else(|| existing.and_then(|e| e.refresh_token.clone())),
        expires_at_epoch: now_epoch() + resp.expires_in,
        scopes,
        display_name,
        email,
        account_id,
        via_wam,
    }
}

/// Coordinates Microsoft OneDrive authentication and provides the shared
/// `GraphClient` for all OneDrive features.
pub struct OneDriveManager {
    http: reqwest::Client,
    client_id: String,
    tokens: Arc<Mutex<Option<StoredTokens>>>,
    app: Arc<OnceLock<AppHandle>>,
    graph: GraphClient,
    db: Arc<OnceLock<Arc<crate::db::Database>>>,
}

impl OneDriveManager {
    pub fn new() -> Self {
        let http = reqwest::Client::builder()
            .user_agent(crate::APP_USER_AGENT)
            .timeout(std::time::Duration::from_secs(30))
            .build()
            .expect("OneDriveManager reqwest::Client");
        let client_id = resolve_client_id();
        let initial = if client_id.is_empty() {
            None
        } else {
            token_store::load()
        };
        let tokens = Arc::new(Mutex::new(initial));
        let app = Arc::new(OnceLock::new());
        let db = Arc::new(OnceLock::new());
        let token_source = Arc::new(OneDriveTokenSource {
            db: Arc::clone(&db),
            http: http.clone(),
            client_id: client_id.clone(),
            tokens: Arc::clone(&tokens),
            app: Arc::clone(&app),
        });
        let graph = GraphClient::new(token_source, crate::APP_USER_AGENT);
        Self {
            http,
            client_id,
            tokens,
            app,
            graph,
            db,
        }
    }

    /// Gives the manager the database holding the Online/Offline toggle.
    pub fn set_database(&self, db: Arc<crate::db::Database>) {
        let _ = self.db.set(db);
    }

    pub fn set_app_handle(&self, app: AppHandle) {
        let _ = self.app.set(app);
    }

    /// Shared Graph client for OneDrive features (#2823–#2826).
    pub fn graph(&self) -> &GraphClient {
        &self.graph
    }

    pub fn has_scope(&self, scope: &str) -> bool {
        let guard = self.tokens.lock();
        guard
            .as_ref()
            .is_some_and(|tok| tok.scopes.iter().any(|s| s.eq_ignore_ascii_case(scope)))
    }

    pub fn status(&self) -> OneDriveAccountStatus {
        let guard = self.tokens.lock();
        let client_configured = !self.client_id.is_empty();
        match guard.as_ref() {
            Some(tok) => OneDriveAccountStatus {
                signed_in: true,
                display_name: tok.display_name.clone(),
                email: tok.email.clone(),
                granted_scopes: tok.scopes.clone(),
                client_configured,
            },
            None => OneDriveAccountStatus {
                signed_in: false,
                display_name: None,
                email: None,
                granted_scopes: Vec::new(),
                client_configured,
            },
        }
    }

    fn emit_status(&self, app: &AppHandle) -> OneDriveAccountStatus {
        let status = self.status();
        let _ = app.emit("onedrive-state-changed", &status);
        status
    }

    fn save_and_emit(
        &self,
        app: &AppHandle,
        stored: StoredTokens,
    ) -> Result<OneDriveAccountStatus, String> {
        token_store::save(&stored)?;
        *self.tokens.lock() = Some(stored);
        Ok(self.emit_status(app))
    }

    pub async fn sign_in(
        &self,
        app: &AppHandle,
        extra_scopes: &[&str],
    ) -> Result<OneDriveAccountStatus, String> {
        if self.client_id.is_empty() {
            return Err(
                "Microsoft OneDrive client ID is not configured for this build.".to_string(),
            );
        }

        let scopes = build_sign_in_scopes(extra_scopes);

        #[cfg(windows)]
        if let Some(hwnd) = main_window_hwnd(app) {
            let client_id = self.client_id.clone();
            let wam_scopes = scopes.clone();
            let wam_res = tokio::task::spawn_blocking(move || {
                let scope_refs: Vec<&str> = wam_scopes.iter().map(String::as_str).collect();
                auth_wam::try_interactive_sign_in(hwnd, &client_id, &scope_refs)
            })
            .await
            .map_err(|e| format!("Windows sign-in task failed: {e}"))?
            .map_err(|e| format_graph_error(&e))?;
            if let Some(wam) = wam_res {
                let stored = StoredTokens {
                    access_token: wam.access_token,
                    refresh_token: None,
                    expires_at_epoch: now_epoch() + 3600,
                    scopes,
                    display_name: wam.display_name,
                    email: wam.email,
                    account_id: wam.account_id,
                    via_wam: true,
                };
                return self.save_and_emit(app, stored);
            }
        }

        let scope_refs: Vec<&str> = scopes.iter().map(String::as_str).collect();
        let resp = auth_pkce::run_pkce_flow(app, &self.http, &self.client_id, &scope_refs, None)
            .await
            .map_err(|e| format_graph_error(&e))?;
        let stored = merge_token_response(None, resp, false, None);
        self.save_and_emit(app, stored)
    }

    /// Ensures `scope` is granted for the signed-in account, prompting only if
    /// needed. Declining consent leaves existing sign-in and other scopes intact.
    pub async fn ensure_scope(
        &self,
        app: &AppHandle,
        scope: &str,
    ) -> Result<OneDriveAccountStatus, String> {
        let current = self
            .tokens
            .lock()
            .clone()
            .ok_or_else(|| format_graph_error(&GraphError::AuthRequired))?;
        if current.scopes.iter().any(|s| s.eq_ignore_ascii_case(scope)) {
            return Ok(self.status());
        }

        let mut combined: Vec<String> = current.scopes.clone();
        combined.push(scope.to_string());
        let scope_refs: Vec<&str> = combined.iter().map(String::as_str).collect();

        let resp = auth_pkce::run_pkce_flow(
            app,
            &self.http,
            &self.client_id,
            &scope_refs,
            current.email.as_deref(),
        )
        .await
        .map_err(|e| format_graph_error(&e))?;
        let updated = merge_token_response(Some(&current), resp, false, None);
        self.save_and_emit(app, updated)
    }

    pub fn sign_out(&self, app: &AppHandle) -> OneDriveAccountStatus {
        *self.tokens.lock() = None;
        token_store::clear();
        self.emit_status(app)
    }
}

#[cfg(windows)]
fn main_window_hwnd(app: &AppHandle) -> Option<isize> {
    let win = app.get_webview_window("main")?;
    let hwnd = win.hwnd().ok()?;
    Some(hwnd.0 as isize)
}

fn build_sign_in_scopes(extra_scopes: &[&str]) -> Vec<String> {
    let mut scopes: Vec<String> = SIGN_IN_SCOPES.iter().map(|s| (*s).to_string()).collect();
    for s in extra_scopes {
        if !scopes
            .iter()
            .any(|existing| existing.eq_ignore_ascii_case(s))
        {
            scopes.push((*s).to_string());
        }
    }
    scopes
}

impl Default for OneDriveManager {
    fn default() -> Self {
        Self::new()
    }
}

pub fn format_graph_error(err: &GraphError) -> String {
    match err {
        GraphError::Offline => {
            "You appear to be offline. Check your internet connection and try again.".to_string()
        }
        GraphError::ConsentDeclined => {
            "Microsoft sign-in or permission request was cancelled.".to_string()
        }
        GraphError::OrgBlocked(_) => {
            "Your organization's policy blocks access to Luminous. Contact your IT administrator."
                .to_string()
        }
        GraphError::NoOneDrive => {
            "This Microsoft account does not have a OneDrive available.".to_string()
        }
        GraphError::AuthRequired => {
            "Your Microsoft session expired. Please sign in again.".to_string()
        }
        GraphError::Throttled => {
            "OneDrive is temporarily busy. Please try again in a moment.".to_string()
        }
        GraphError::ResyncRequired => {
            "OneDrive asked Luminous to re-read the folder from scratch. Try again.".to_string()
        }
        GraphError::Http { status: 401, .. } => {
            "Your Microsoft session expired. Please sign in again.".to_string()
        }
        GraphError::Http { message, .. } => message.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_errors_in_plain_language() {
        assert!(format_graph_error(&GraphError::ConsentDeclined).contains("cancelled"));
        assert!(
            format_graph_error(&GraphError::OrgBlocked("53003".into())).contains("organization")
        );
        assert!(format_graph_error(&GraphError::NoOneDrive).contains("OneDrive"));
        assert!(format_graph_error(&GraphError::Offline).contains("offline"));
        let msg_401 = format_graph_error(&GraphError::Http {
            status: 401,
            message: "Unauthenticated".into(),
        });
        assert!(msg_401.contains("session expired"));
        assert!(!msg_401.contains("Sign out"));
    }

    #[test]
    fn build_sign_in_scopes_merges_and_deduplicates() {
        assert_eq!(
            build_sign_in_scopes(&[]),
            vec!["openid".to_string(), "offline_access".to_string()]
        );
        assert_eq!(
            build_sign_in_scopes(&["Files.ReadWrite.AppFolder", "files.read", "OPENID"]),
            vec![
                "openid".to_string(),
                "offline_access".to_string(),
                "Files.ReadWrite.AppFolder".to_string(),
                "files.read".to_string(),
            ]
        );
    }

    #[test]
    fn expire_session_clears_tokens() {
        let tokens = Arc::new(Mutex::new(Some(StoredTokens {
            access_token: "tok".into(),
            refresh_token: Some("ref".into()),
            expires_at_epoch: 12345,
            scopes: vec!["openid".into()],
            display_name: Some("User".into()),
            email: Some("user@example.com".into()),
            account_id: None,
            via_wam: false,
        })));
        let source = OneDriveTokenSource {
            db: Arc::new(OnceLock::new()),
            http: reqwest::Client::new(),
            client_id: "cid".into(),
            tokens: Arc::clone(&tokens),
            app: Arc::new(OnceLock::new()),
        };
        source.expire_session();
        assert!(tokens.lock().is_none());
    }

    #[tokio::test]
    async fn offline_token_source_refuses_even_a_valid_token() {
        let dir = tempfile::tempdir().unwrap();
        let db = Arc::new(crate::db::Database::new(dir.path().to_path_buf()).unwrap());
        db.pool
            .get()
            .unwrap()
            .execute(
                "INSERT OR REPLACE INTO app_state (key, value) VALUES (?1, 'false')",
                [crate::commands::context::ONLINE_ENABLED_KEY],
            )
            .unwrap();
        let gate = Arc::new(OnceLock::new());
        let _ = gate.set(db);
        let source = OneDriveTokenSource {
            db: gate,
            http: reqwest::Client::new(),
            client_id: "cid".into(),
            tokens: Arc::new(Mutex::new(None)),
            app: Arc::new(OnceLock::new()),
        };

        assert!(matches!(
            source.access_token().await,
            Err(GraphError::Offline)
        ));
        assert!(matches!(
            source.force_refresh().await,
            Err(GraphError::Offline)
        ));
    }

    #[test]
    fn stored_tokens_debug_redacts_secrets() {
        let tok = StoredTokens {
            access_token: "super-secret-access".into(),
            refresh_token: Some("super-secret-refresh".into()),
            expires_at_epoch: 12345,
            scopes: vec!["openid".into()],
            display_name: Some("User".into()),
            email: Some("user@example.com".into()),
            account_id: None,
            via_wam: false,
        };
        let dbg = format!("{tok:?}");
        assert!(!dbg.contains("super-secret-access"));
        assert!(!dbg.contains("super-secret-refresh"));
        assert!(dbg.contains("[REDACTED]"));
    }
}
