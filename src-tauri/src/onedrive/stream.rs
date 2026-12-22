//! Turns a OneDrive song location into something playable (#2824).
//!
//! A song is stored as `onedrive://<driveId>/<itemId>`. Opening it asks Graph
//! for the file's short-lived, pre-authenticated download link, which the
//! Range reader in `media_source` streams from. The link acts as a credential:
//! it is held in memory only, never written to the database or logs. Links are
//! reused for a few minutes (a preload, the play that follows and a waveform
//! read open the same file), and resolved afresh when one has expired mid-track.
//!
//! The audio engine opens tracks on its own threads, outside any async runtime,
//! while `GraphClient` is async; [`resolve_download_url`] bridges the two on a
//! scoped thread so it is safe to call from any thread.

use std::collections::HashMap;
use std::sync::{LazyLock, OnceLock};
use std::time::{Duration, Instant};

use luminous_remote::onedrive::GraphClient;
use parking_lot::Mutex;

use super::music_source::parse_location;

/// How long a resolved link is reused. Graph's links last about an hour.
const LINK_REUSE: Duration = Duration::from_secs(10 * 60);

static GRAPH: OnceLock<GraphClient> = OnceLock::new();

static LINKS: LazyLock<Mutex<HashMap<String, (String, Instant)>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

static CLIENT: LazyLock<reqwest::blocking::Client> = LazyLock::new(|| {
    reqwest::blocking::Client::builder()
        .user_agent(crate::media_source::AUDIO_USER_AGENT)
        .timeout(Duration::from_secs(30))
        .tcp_keepalive(Duration::from_secs(60))
        .build()
        .expect("OneDrive blocking HTTP client")
});

/// The blocking HTTP client used for Range reads against download links.
pub(crate) fn blocking_client() -> &'static reqwest::blocking::Client {
    &CLIENT
}

/// Makes OneDrive locations playable, using the app's shared Graph client.
/// Called once at startup.
pub fn install(graph: GraphClient) {
    let _ = GRAPH.set(graph);
}

/// Forgets every resolved link, e.g. on sign-out.
pub fn forget_links() {
    LINKS.lock().clear();
}

/// The download link for a `onedrive://` location. `fresh` skips the reuse
/// window, for a link the server has just refused. Errors are plain-language
/// and name no link.
pub fn resolve_download_url(location: &str, fresh: bool) -> Result<String, String> {
    let (drive_id, item_id) =
        parse_location(location).ok_or_else(|| format!("Not a OneDrive song: '{location}'"))?;
    if !fresh {
        if let Some((url, at)) = LINKS.lock().get(location) {
            if at.elapsed() < LINK_REUSE {
                return Ok(url.clone());
            }
        }
    }
    let graph = GRAPH
        .get()
        .ok_or_else(|| "OneDrive isn't available in this session".to_string())?
        .clone();
    let (drive_id, item_id) = (drive_id.to_string(), item_id.to_string());
    let resolved = std::thread::scope(|scope| {
        scope
            .spawn(|| tauri::async_runtime::block_on(graph.download_url(&drive_id, &item_id)))
            .join()
    })
    .map_err(|_| "OneDrive link lookup failed".to_string())?
    .map_err(|e| super::format_graph_error(&e))?;
    LINKS
        .lock()
        .insert(location.to_string(), (resolved.clone(), Instant::now()));
    Ok(resolved)
}
