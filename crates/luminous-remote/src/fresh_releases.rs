//! ListenBrainz fresh-releases HTTP client (#2298).
//!
//! Queries the keyless `GET /1/explore/fresh-releases/` endpoint and
//! normalizes each entry into a [`FreshReleaseHit`].

use serde::{Deserialize, Serialize};

pub const LISTENBRAINZ_API_BASE: &str = "https://api.listenbrainz.org/1";
/// How many days after its release date a release still counts as fresh.
pub const DEFAULT_FRESH_RELEASES_DAYS: u8 = 30;

/// One recent release returned by ListenBrainz's fresh-releases feed.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct FreshReleaseHit {
    pub release_group_mbid: String,
    pub release_mbid: Option<String>,
    pub release_name: String,
    pub artist_credit_name: String,
    pub artist_mbids: Vec<String>,
    pub release_date: String,
    pub primary_type: Option<String>,
    pub caa_release_mbid: Option<String>,
}

#[derive(Debug, Deserialize)]
struct FreshReleasesEnvelope {
    payload: Option<FreshReleasesPayload>,
}

#[derive(Debug, Deserialize)]
struct FreshReleasesPayload {
    #[serde(default)]
    releases: Vec<FreshReleaseWireItem>,
}

#[derive(Debug, Deserialize)]
struct FreshReleaseWireItem {
    release_group_mbid: Option<String>,
    release_mbid: Option<String>,
    release_name: Option<String>,
    artist_credit_name: Option<String>,
    #[serde(default)]
    artist_mbids: Vec<String>,
    release_date: Option<String>,
    release_group_primary_type: Option<String>,
    caa_release_mbid: Option<String>,
}

/// Fetches recent releases from ListenBrainz's keyless fresh-releases feed.
pub async fn fetch_fresh_releases(
    client: &reqwest::Client,
    days: u8,
) -> Result<Vec<FreshReleaseHit>, String> {
    fetch_fresh_releases_from_base(client, LISTENBRAINZ_API_BASE, days).await
}

/// Testable entry point targeting an arbitrary base URL (e.g. a `wiremock` server).
pub async fn fetch_fresh_releases_from_base(
    client: &reqwest::Client,
    base_url: &str,
    days: u8,
) -> Result<Vec<FreshReleaseHit>, String> {
    let clamped_days = days.clamp(1, 90);
    let base = base_url.trim_end_matches('/');
    let mut url = reqwest::Url::parse(&format!("{base}/explore/fresh-releases/"))
        .map_err(|e| format!("Invalid ListenBrainz fresh-releases URL: {e}"))?;
    url.query_pairs_mut()
        .append_pair("days", &clamped_days.to_string())
        .append_pair("past", "true")
        .append_pair("future", "true")
        .append_pair("sort", "release_date");

    let resp = client
        .get(url)
        .send()
        .await
        .map_err(|e| format!("ListenBrainz fresh-releases request failed: {e}"))?;

    if !resp.status().is_success() {
        return Err(format!(
            "ListenBrainz fresh-releases returned HTTP {}",
            resp.status()
        ));
    }

    let envelope: FreshReleasesEnvelope = resp
        .json()
        .await
        .map_err(|e| format!("Unreadable ListenBrainz fresh-releases response: {e}"))?;

    let raw_releases = envelope.payload.map(|p| p.releases).unwrap_or_default();
    Ok(normalize_releases(raw_releases))
}

fn normalize_opt(raw: Option<String>) -> Option<String> {
    raw.map(|s| s.trim().to_string()).filter(|s| !s.is_empty())
}

fn normalize_releases(items: Vec<FreshReleaseWireItem>) -> Vec<FreshReleaseHit> {
    let mut hits = Vec::with_capacity(items.len());
    for item in items {
        let Some(release_group_mbid) =
            normalize_opt(item.release_group_mbid).map(|s| s.to_lowercase())
        else {
            continue;
        };
        let Some(release_name) = normalize_opt(item.release_name) else {
            continue;
        };
        let Some(artist_credit_name) = normalize_opt(item.artist_credit_name) else {
            continue;
        };
        let artist_mbids: Vec<String> = item
            .artist_mbids
            .into_iter()
            .map(|s| s.trim().to_lowercase())
            .filter(|s| !s.is_empty())
            .collect();
        if artist_mbids.is_empty() {
            continue;
        }
        let release_date = normalize_opt(item.release_date).unwrap_or_default();
        let release_mbid = normalize_opt(item.release_mbid).map(|s| s.to_lowercase());
        let primary_type = normalize_opt(item.release_group_primary_type);
        let caa_release_mbid = normalize_opt(item.caa_release_mbid).map(|s| s.to_lowercase());

        hits.push(FreshReleaseHit {
            release_group_mbid,
            release_mbid,
            release_name,
            artist_credit_name,
            artist_mbids,
            release_date,
            primary_type,
            caa_release_mbid,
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
    async fn parses_and_normalizes_fresh_releases() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/explore/fresh-releases/"))
            .and(query_param("days", "30"))
            .and(query_param("past", "true"))
            .and(query_param("future", "true"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "payload": {
                    "releases": [
                        {
                            "release_group_mbid": "RG-1 ",
                            "release_mbid": "REL-1",
                            "release_name": " New Album ",
                            "artist_credit_name": " Kings of Leon ",
                            "artist_mbids": ["MBID-A ", ""],
                            "release_date": "2026-11-20",
                            "release_group_primary_type": "Album",
                            "caa_release_mbid": "CAA-1"
                        },
                        {
                            "release_group_mbid": "rg-no-artist",
                            "release_name": "Orphan",
                            "artist_credit_name": "Nobody",
                            "artist_mbids": []
                        },
                        {
                            "release_group_mbid": "",
                            "release_name": "No MBID",
                            "artist_credit_name": "Artist",
                            "artist_mbids": ["mbid-b"]
                        }
                    ]
                }
            })))
            .mount(&server)
            .await;

        let client = reqwest::Client::new();
        let hits =
            fetch_fresh_releases_from_base(&client, &server.uri(), DEFAULT_FRESH_RELEASES_DAYS)
                .await
                .unwrap();

        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].release_group_mbid, "rg-1");
        assert_eq!(hits[0].release_mbid.as_deref(), Some("rel-1"));
        assert_eq!(hits[0].release_name, "New Album");
        assert_eq!(hits[0].artist_credit_name, "Kings of Leon");
        assert_eq!(hits[0].artist_mbids, vec!["mbid-a".to_string()]);
        assert_eq!(hits[0].release_date, "2026-11-20");
        assert_eq!(hits[0].primary_type.as_deref(), Some("Album"));
        assert_eq!(hits[0].caa_release_mbid.as_deref(), Some("caa-1"));
    }

    #[tokio::test]
    async fn returns_err_on_http_failure() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/explore/fresh-releases/"))
            .respond_with(ResponseTemplate::new(503))
            .mount(&server)
            .await;

        let client = reqwest::Client::new();
        let err = fetch_fresh_releases_from_base(&client, &server.uri(), 30)
            .await
            .unwrap_err();
        assert!(err.contains("503"));
    }
}
