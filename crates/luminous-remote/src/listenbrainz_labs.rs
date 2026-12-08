//! ListenBrainz Labs similar-artists HTTP client (#2289, #2297).
//!
//! Queries `labs.api.listenbrainz.org/similar-artists/json` for a single
//! MusicBrainz artist ID and normalizes scores to `[0.0, 1.0]`.

use serde::{Deserialize, Serialize};
use std::error::Error as _;

pub const LISTENBRAINZ_LABS_BASE_URL: &str = "https://labs.api.listenbrainz.org";
pub const DEFAULT_SIMILAR_ARTISTS_ALGORITHM: &str =
    "session_based_days_7500_session_300_contribution_5_threshold_10_limit_100_filter_True_skip_30";

/// One similar-artist hit returned by ListenBrainz Labs, with `score` normalized
/// to `[0.0, 1.0]` relative to the top hit in the response.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SimilarArtistHit {
    pub artist_mbid: Option<String>,
    pub name: String,
    pub score: f64,
}

#[derive(Debug, Deserialize)]
struct SimilarArtistResponseItem {
    artist_mbid: Option<String>,
    name: Option<String>,
    score: Option<f64>,
}

/// Fetches similar artists for one MusicBrainz artist ID from ListenBrainz Labs.
pub async fn fetch_similar_artists(
    client: &reqwest::Client,
    artist_mbid: &str,
) -> Result<Vec<SimilarArtistHit>, String> {
    fetch_similar_artists_from_base(client, LISTENBRAINZ_LABS_BASE_URL, artist_mbid).await
}

/// Testable entry point targeting an arbitrary base URL (e.g. a `wiremock` server).
pub async fn fetch_similar_artists_from_base(
    client: &reqwest::Client,
    base_url: &str,
    artist_mbid: &str,
) -> Result<Vec<SimilarArtistHit>, String> {
    let mbid = artist_mbid.trim();
    if mbid.is_empty() {
        return Ok(Vec::new());
    }

    let base = base_url.trim_end_matches('/');
    let mut url = reqwest::Url::parse(&format!("{base}/similar-artists/json"))
        .map_err(|e| format!("Invalid ListenBrainz Labs URL: {e}"))?;
    url.query_pairs_mut()
        .append_pair("artist_mbids", mbid)
        .append_pair("algorithm", DEFAULT_SIMILAR_ARTISTS_ALGORITHM);

    let resp = client
        .get(url)
        .send()
        .await
        .map_err(|e| format_reqwest_error(&e))?;

    if !resp.status().is_success() {
        return Err(format!("ListenBrainz Labs returned HTTP {}", resp.status()));
    }

    let items: Vec<SimilarArtistResponseItem> = resp
        .json()
        .await
        .map_err(|e| format!("Unreadable ListenBrainz Labs response: {e}"))?;

    Ok(normalize_hits(items))
}

fn format_reqwest_error(err: &reqwest::Error) -> String {
    let mut msg = format!("ListenBrainz Labs request failed: {err}");
    let mut source = err.source();
    while let Some(cause) = source {
        msg.push_str(&format!(": {cause}"));
        source = cause.source();
    }
    if err.is_timeout() && !msg.to_ascii_lowercase().contains("timed out") {
        msg.push_str(" (timed out)");
    }
    msg
}

fn normalize_hits(items: Vec<SimilarArtistResponseItem>) -> Vec<SimilarArtistHit> {
    let max_score = items.iter().filter_map(|i| i.score).fold(0.0f64, f64::max);
    let mut hits = Vec::with_capacity(items.len());
    for item in items {
        let Some(raw_name) = item.name else {
            continue;
        };
        let name = raw_name.trim().to_string();
        if name.is_empty() {
            continue;
        }
        let norm = if max_score > 0.0 {
            (item.score.unwrap_or(0.0).max(0.0) / max_score).clamp(0.0, 1.0)
        } else {
            0.5
        };
        let artist_mbid = item
            .artist_mbid
            .map(|s| s.trim().to_lowercase())
            .filter(|s| !s.is_empty());
        hits.push(SimilarArtistHit {
            artist_mbid,
            name,
            score: norm,
        });
    }
    hits
}

#[cfg(test)]
mod tests {
    use super::*;
    use wiremock::matchers::{method, path, query_param};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    #[tokio::test]
    async fn parses_and_normalizes_similar_artists() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/similar-artists/json"))
            .and(query_param("artist_mbids", "mbid-seed"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!([
                { "artist_mbid": "MBID-A ", "name": " Beach House ", "score": 200.0 },
                { "artist_mbid": "", "name": "Grouper", "score": 100.0 },
                { "artist_mbid": "mbid-empty", "name": "  ", "score": 50.0 }
            ])))
            .mount(&server)
            .await;

        let client = reqwest::Client::new();
        let hits = fetch_similar_artists_from_base(&client, &server.uri(), "mbid-seed")
            .await
            .unwrap();

        assert_eq!(hits.len(), 2);
        assert_eq!(hits[0].name, "Beach House");
        assert_eq!(hits[0].artist_mbid.as_deref(), Some("mbid-a"));
        assert!((hits[0].score - 1.0).abs() < 1e-6);

        assert_eq!(hits[1].name, "Grouper");
        assert_eq!(hits[1].artist_mbid, None);
        assert!((hits[1].score - 0.5).abs() < 1e-6);
    }

    #[tokio::test]
    async fn returns_err_on_http_failure() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/similar-artists/json"))
            .respond_with(ResponseTemplate::new(503))
            .mount(&server)
            .await;

        let client = reqwest::Client::new();
        let err = fetch_similar_artists_from_base(&client, &server.uri(), "mbid-seed")
            .await
            .unwrap_err();
        assert!(err.contains("503"));
    }

    #[tokio::test]
    async fn timeout_error_includes_cause_beyond_url() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/similar-artists/json"))
            .respond_with(
                ResponseTemplate::new(200).set_delay(std::time::Duration::from_millis(250)),
            )
            .mount(&server)
            .await;

        let client = reqwest::Client::builder()
            .timeout(std::time::Duration::from_millis(50))
            .build()
            .unwrap();
        let err = fetch_similar_artists_from_base(&client, &server.uri(), "mbid-seed")
            .await
            .unwrap_err();
        assert!(
            err.contains("timed out"),
            "expected timeout cause in error, got: {err}"
        );
    }
}
