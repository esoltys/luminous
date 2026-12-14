//! System-browser OAuth2 + PKCE loopback redirect flow for Microsoft Entra.
//!
//! Used on Linux (Flatpak, AppImage, native) and on Windows builds when the
//! Web Account Manager broker is unavailable.

use std::time::Duration;

use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use luminous_remote::onedrive::{
    build_authorize_url, exchange_code, GraphError, PkcePair, TokenResponse, DEFAULT_AUTHORITY,
};
use rand::Rng;
use tauri::{AppHandle, Emitter};
use tauri_plugin_opener::OpenerExt;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

const CALLBACK_TIMEOUT: Duration = Duration::from_secs(180);

const SUCCESS_HTML: &str = "<!doctype html><html><body style=\"font-family:system-ui,sans-serif;background:#111;color:#eee;display:flex;align-items:center;justify-content:center;height:100vh;margin:0\"><div style=\"text-align:center\"><h2>Signed in to Luminous</h2><p>You can close this tab and return to Luminous.</p></div></body></html>";
const ERROR_HTML: &str = "<!doctype html><html><body style=\"font-family:system-ui,sans-serif;background:#111;color:#eee;display:flex;align-items:center;justify-content:center;height:100vh;margin:0\"><div style=\"text-align:center\"><h2>Sign-in cancelled</h2><p>You can close this tab and return to Luminous.</p></div></body></html>";

struct BrowserWaitGuard<'a>(&'a AppHandle);
impl Drop for BrowserWaitGuard<'_> {
    fn drop(&mut self) {
        let _ = self.0.emit("onedrive-auth-browser-waiting", false);
    }
}

pub async fn run_pkce_flow(
    app: &AppHandle,
    http: &reqwest::Client,
    client_id: &str,
    scopes: &[&str],
    login_hint: Option<&str>,
) -> Result<TokenResponse, GraphError> {
    let listener = TcpListener::bind("127.0.0.1:0")
        .await
        .map_err(|e| GraphError::Http {
            status: 0,
            message: format!("Could not start local sign-in listener: {e}"),
        })?;
    let port = listener
        .local_addr()
        .map_err(|e| GraphError::Http {
            status: 0,
            message: format!("Could not read local sign-in port: {e}"),
        })?
        .port();
    let redirect_uri = format!("http://127.0.0.1:{port}/callback");

    let pkce = PkcePair::generate();
    let mut state_bytes = [0u8; 16];
    rand::rng().fill_bytes(&mut state_bytes);
    let expected_state = URL_SAFE_NO_PAD.encode(state_bytes);

    let auth_url = build_authorize_url(
        DEFAULT_AUTHORITY,
        client_id,
        &redirect_uri,
        scopes,
        &expected_state,
        &pkce.challenge,
        login_hint,
    );

    app.opener()
        .open_url(&auth_url, None::<&str>)
        .map_err(|e| GraphError::Http {
            status: 0,
            message: format!("Could not open browser for Microsoft sign-in: {e}"),
        })?;

    let _ = app.emit("onedrive-auth-browser-waiting", true);
    let _browser_guard = BrowserWaitGuard(app);

    let code = tokio::time::timeout(CALLBACK_TIMEOUT, await_callback(&listener, &expected_state))
        .await
        .map_err(|_| GraphError::ConsentDeclined)??;

    exchange_code(
        http,
        DEFAULT_AUTHORITY,
        client_id,
        &redirect_uri,
        &code,
        &pkce.verifier,
    )
    .await
}

async fn await_callback(
    listener: &TcpListener,
    expected_state: &str,
) -> Result<String, GraphError> {
    loop {
        let (mut socket, _) = listener.accept().await.map_err(|e| GraphError::Http {
            status: 0,
            message: format!("Sign-in listener error: {e}"),
        })?;

        let mut buf = [0u8; 4096];
        let n = socket.read(&mut buf).await.unwrap_or(0);
        if n == 0 {
            continue;
        }
        let req = String::from_utf8_lossy(&buf[..n]);
        let first_line = req.lines().next().unwrap_or("");
        let path = first_line.split_whitespace().nth(1).unwrap_or("");
        if !path.starts_with("/callback") {
            let _ = socket
                .write_all(
                    b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                )
                .await;
            continue;
        }

        let query = path.split_once('?').map(|(_, q)| q).unwrap_or("");
        let mut code: Option<String> = None;
        let mut state: Option<String> = None;
        let mut error: Option<String> = None;
        let mut error_desc: Option<String> = None;

        for pair in query.split('&') {
            let Some((k, v)) = pair.split_once('=') else {
                continue;
            };
            let decoded = percent_encoding::percent_decode_str(v)
                .decode_utf8_lossy()
                .into_owned();
            match k {
                "code" => code = Some(decoded),
                "state" => state = Some(decoded),
                "error" => error = Some(decoded),
                "error_description" => error_desc = Some(decoded),
                _ => {}
            }
        }

        if let Some(err) = error {
            let _ = write_html_response(&mut socket, ERROR_HTML).await;
            if err == "access_denied" {
                return Err(GraphError::ConsentDeclined);
            }
            return Err(GraphError::Http {
                status: 400,
                message: error_desc.unwrap_or(err),
            });
        }

        if state.as_deref() != Some(expected_state) {
            let _ = write_html_response(&mut socket, ERROR_HTML).await;
            return Err(GraphError::Http {
                status: 400,
                message: "Sign-in state mismatch".to_string(),
            });
        }

        if let Some(c) = code {
            let _ = write_html_response(&mut socket, SUCCESS_HTML).await;
            return Ok(c);
        }

        let _ = write_html_response(&mut socket, ERROR_HTML).await;
        return Err(GraphError::ConsentDeclined);
    }
}

async fn write_html_response(
    socket: &mut tokio::net::TcpStream,
    html: &str,
) -> std::io::Result<()> {
    let resp = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
        html.len(),
        html
    );
    socket.write_all(resp.as_bytes()).await?;
    socket.flush().await
}
