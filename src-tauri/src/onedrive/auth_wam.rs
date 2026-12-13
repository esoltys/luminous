//! Windows Web Account Manager (WAM) integration.
//!
//! Uses `WebAuthenticationCoreManager` so the account already signed in on
//! Windows is offered with one click and tokens refresh silently. Returns
//! `Ok(None)` when the system broker is unavailable (e.g. unpackaged builds or
//! missing broker redirect registration), allowing the caller to fall back to
//! the system-browser PKCE flow.

use luminous_remote::onedrive::GraphError;
use windows::core::HSTRING;
use windows::Security::Authentication::Web::Core::{
    WebAuthenticationCoreManager, WebTokenRequest, WebTokenRequestResult, WebTokenRequestStatus,
};
use windows::Security::Credentials::WebAccountProvider;
use windows::Win32::Foundation::HWND;
use windows::Win32::System::WinRT::IWebAuthenticationCoreManagerInterop;

#[derive(Debug, Clone)]
pub struct WamToken {
    pub access_token: String,
    pub account_id: Option<String>,
    pub display_name: Option<String>,
    pub email: Option<String>,
}

fn find_microsoft_provider() -> Option<WebAccountProvider> {
    let authority = HSTRING::from("https://login.microsoft.com");
    let sub_authority = HSTRING::from("consumers");
    if let Ok(op) = WebAuthenticationCoreManager::FindAccountProviderWithAuthorityAsync(
        &authority,
        &sub_authority,
    ) {
        if let Ok(provider) = op.join() {
            return Some(provider);
        }
    }
    WebAuthenticationCoreManager::FindAccountProviderAsync(&authority)
        .ok()?
        .join()
        .ok()
}

fn extract_result(result: WebTokenRequestResult) -> Result<Option<WamToken>, GraphError> {
    let status = result
        .ResponseStatus()
        .map_err(|_| GraphError::AuthRequired)?;
    match status {
        WebTokenRequestStatus::Success => {
            let responses = result
                .ResponseData()
                .map_err(|_| GraphError::AuthRequired)?;
            let first = responses.GetAt(0).map_err(|_| GraphError::AuthRequired)?;
            let access_token = first
                .Token()
                .map(|s| s.to_string())
                .map_err(|_| GraphError::AuthRequired)?;
            let web_account = first.WebAccount().ok();
            let account_id = web_account
                .as_ref()
                .and_then(|a| a.Id().ok())
                .map(|s| s.to_string());
            let email = web_account
                .as_ref()
                .and_then(|a| a.UserName().ok())
                .map(|s| s.to_string())
                .filter(|s| !s.is_empty());
            Ok(Some(WamToken {
                access_token,
                account_id,
                display_name: email.clone(),
                email,
            }))
        }
        WebTokenRequestStatus::UserCancel => Err(GraphError::ConsentDeclined),
        WebTokenRequestStatus::UserInteractionRequired => Err(GraphError::AuthRequired),
        // ProviderError / AccountSwitch: broker unavailable or not configured for this build;
        // return Ok(None) so caller transparently falls back to PKCE.
        _ => Ok(None),
    }
}

pub fn try_silent_token(
    client_id: &str,
    account_id: &str,
    scopes: &[&str],
) -> Result<Option<WamToken>, GraphError> {
    let Some(provider) = find_microsoft_provider() else {
        return Ok(None);
    };
    let account =
        match WebAuthenticationCoreManager::FindAccountAsync(&provider, &HSTRING::from(account_id))
        {
            Ok(op) => match op.join() {
                Ok(acc) => acc,
                Err(_) => return Ok(None),
            },
            Err(_) => return Ok(None),
        };
    let scope_str = HSTRING::from(scopes.join(" "));
    let client_h = HSTRING::from(client_id);
    let Ok(request) = WebTokenRequest::Create(&provider, &scope_str, &client_h) else {
        return Ok(None);
    };
    let Ok(op) =
        WebAuthenticationCoreManager::GetTokenSilentlyWithWebAccountAsync(&request, &account)
    else {
        return Ok(None);
    };
    let Ok(result) = op.join() else {
        return Ok(None);
    };
    extract_result(result)
}

pub fn try_interactive_sign_in(
    hwnd: isize,
    client_id: &str,
    scopes: &[&str],
) -> Result<Option<WamToken>, GraphError> {
    let Some(provider) = find_microsoft_provider() else {
        return Ok(None);
    };
    let scope_str = HSTRING::from(scopes.join(" "));
    let client_h = HSTRING::from(client_id);
    let Ok(request) = WebTokenRequest::Create(&provider, &scope_str, &client_h) else {
        return Ok(None);
    };

    let interop: IWebAuthenticationCoreManagerInterop = match windows::core::factory::<
        WebAuthenticationCoreManager,
        IWebAuthenticationCoreManagerInterop,
    >() {
        Ok(i) => i,
        Err(_) => return Ok(None),
    };

    // SAFETY: `hwnd` is the valid main application window handle on the current session.
    let op: windows_future::IAsyncOperation<WebTokenRequestResult> = unsafe {
        match interop.RequestTokenForWindowAsync(HWND(hwnd as *mut _), &request) {
            Ok(op) => op,
            Err(_) => return Ok(None),
        }
    };
    let Ok(result) = op.join() else {
        return Ok(None);
    };
    extract_result(result)
}
