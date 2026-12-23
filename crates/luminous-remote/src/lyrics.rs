//! Online lyrics lookup client (#1767).
//!
//! Tries LRCLIB (synced `.lrc` lyrics, preferred) and NetEase Cloud Music
//! before falling back to Lyrics.ovh (plain text only).

use crate::http::client_builder;
use anyhow::{anyhow, Result};
use reqwest::Client;
use serde::{Deserialize, Serialize};
use std::time::Duration;

#[derive(Deserialize, Debug)]
pub(crate) struct LrcLibResponse {
    pub _id: Option<i64>,
    #[serde(rename = "syncedLyrics")]
    pub synced_lyrics: Option<String>,
    #[serde(rename = "plainLyrics")]
    pub plain_lyrics: Option<String>,
}

#[derive(Deserialize, Debug)]
pub(crate) struct LyricsOvhResponse {
    pub lyrics: Option<String>,
}

#[derive(Deserialize, Debug)]
pub(crate) struct NetEaseSearchResponse {
    pub result: Option<NetEaseSearchResult>,
}

#[derive(Deserialize, Debug)]
pub(crate) struct NetEaseSearchResult {
    pub songs: Option<Vec<NetEaseSong>>,
}

#[derive(Deserialize, Debug)]
#[allow(dead_code)]
pub(crate) struct NetEaseSong {
    pub id: i64,
    pub name: Option<String>,
    pub ar: Option<Vec<NetEaseArtist>>,
    pub dt: Option<i64>,
}

#[derive(Deserialize, Debug)]
#[allow(dead_code)]
pub(crate) struct NetEaseArtist {
    pub name: Option<String>,
}

#[derive(Deserialize, Debug)]
pub(crate) struct NetEaseLyricResponse {
    pub lrc: Option<NetEaseLyricData>,
}

#[derive(Deserialize, Debug)]
pub(crate) struct NetEaseLyricData {
    pub lyric: Option<String>,
}

/// NetEase search results only count as a match when their duration is within
/// this many milliseconds of the local file's.
const NETEASE_DURATION_TOLERANCE_MS: i64 = 8000;

/// Picks the search result whose duration is closest to `duration_sec`.
pub(crate) fn pick_netease_song(songs: &[NetEaseSong], duration_sec: u32) -> Option<&NetEaseSong> {
    if duration_sec == 0 {
        return songs.first();
    }
    let target_ms = i64::from(duration_sec) * 1000;
    songs
        .iter()
        .filter_map(|s| s.dt.map(|dt| (s, (dt - target_ms).abs())))
        .filter(|(_, diff)| *diff <= NETEASE_DURATION_TOLERANCE_MS)
        .min_by_key(|(_, diff)| *diff)
        .map(|(s, _)| s)
}

/// Returns true if `text` contains at least one standard LRC timestamp tag (`[MM:SS`).
pub fn is_synced_lrc(text: &str) -> bool {
    let bytes = text.as_bytes();
    if bytes.len() < 6 {
        return false;
    }
    for i in 0..(bytes.len() - 5) {
        if bytes[i] == b'['
            && bytes[i + 1].is_ascii_digit()
            && bytes[i + 2].is_ascii_digit()
            && bytes[i + 3] == b':'
            && bytes[i + 4].is_ascii_digit()
            && bytes[i + 5].is_ascii_digit()
        {
            return true;
        }
    }
    false
}

/// Clean featured artist annotations (e.g., "(feat. ...)", "[ft. ...]", "feat. ...") from a string.
pub fn clean_featured(text: &str) -> String {
    let mut cleaned = text.to_string();
    let lower = cleaned.to_lowercase();
    for marker in &[
        " (feat.",
        " [feat.",
        " (ft.",
        " [ft.",
        " (featuring ",
        " [featuring ",
        " feat.",
        " ft.",
        " feat ",
        " ft ",
        " featuring ",
    ] {
        if let Some(pos) = lower.find(marker) {
            cleaned.truncate(pos);
            break;
        }
    }
    let trimmed = cleaned.trim();
    if trimmed.is_empty() {
        text.trim().to_string()
    } else {
        trimmed.to_string()
    }
}

/// Clean featured artist annotations (e.g., "(feat. ...)", "[ft. ...]") from title.
pub fn clean_featured_title(title: &str) -> String {
    clean_featured(title)
}

/// Clean featured artist annotations (e.g., "feat. ...", "ft. ...", "(feat. ...)") from artist.
pub fn clean_featured_artist(artist: &str) -> String {
    clean_featured(artist)
}

/// Configurable endpoint URLs for lyric providers.
#[derive(Clone, Debug)]
pub struct LyricsEndpoints {
    pub lrclib_base_url: String,
    pub netease_base_url: String,
    pub lyrics_ovh_base_url: String,
}

impl Default for LyricsEndpoints {
    fn default() -> Self {
        Self {
            lrclib_base_url: "https://lrclib.net".to_string(),
            netease_base_url: "https://music.163.com".to_string(),
            lyrics_ovh_base_url: "https://api.lyrics.ovh".to_string(),
        }
    }
}

/// Supported online lyric providers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LyricsProvider {
    LrcLib,
    NetEase,
    LyricsOvh,
}

impl std::fmt::Display for LyricsProvider {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::LrcLib => write!(f, "LRCLIB"),
            Self::NetEase => write!(f, "NetEase Cloud Music"),
            Self::LyricsOvh => write!(f, "Lyrics.ovh"),
        }
    }
}

/// Request parameters for online lyrics resolution.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LyricsQuery {
    pub artist: String,
    pub title: String,
    pub album: Option<String>,
    pub duration_sec: u32,
}

impl LyricsQuery {
    pub fn new(artist: impl Into<String>, title: impl Into<String>) -> Self {
        Self {
            artist: artist.into(),
            title: title.into(),
            album: None,
            duration_sec: 0,
        }
    }

    pub fn with_album(mut self, album: impl Into<String>) -> Self {
        let alb = album.into();
        self.album = if alb.trim().is_empty() {
            None
        } else {
            Some(alb)
        };
        self
    }

    pub fn with_duration(mut self, duration_sec: u32) -> Self {
        self.duration_sec = duration_sec;
        self
    }
}

/// Resolved lyrics and provider provenance.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LyricsResult {
    pub text: String,
    pub is_synced: bool,
    pub provider: LyricsProvider,
}

/// No provider asked could be reached, so whether there are lyrics is unknown.
#[derive(Debug)]
pub struct ProvidersUnreachable;

impl std::fmt::Display for ProvidersUnreachable {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("no lyrics provider could be reached")
    }
}

impl std::error::Error for ProvidersUnreachable {}

/// One provider request's lyrics, if it had any. Sets `answered` unless the
/// request never got a reply.
fn found(
    answered: &mut bool,
    provider: LyricsProvider,
    fetched: Result<String>,
) -> Option<LyricsResult> {
    let unreachable = fetched.as_ref().err().is_some_and(|e| {
        e.downcast_ref::<reqwest::Error>()
            .is_some_and(|e| e.is_connect() || e.is_timeout() || e.is_request())
    });
    *answered |= !unreachable;
    fetched.ok().map(|text| LyricsResult {
        is_synced: is_synced_lrc(&text),
        text,
        provider,
    })
}

/// Holds the HTTP client and endpoint configuration used for provider requests.
#[derive(Clone)]
pub struct LyricsClient {
    client: Client,
    endpoints: LyricsEndpoints,
}

pub type LyricsManager = LyricsClient;

impl LyricsClient {
    pub fn new(user_agent: &str) -> Self {
        Self::with_endpoints(LyricsEndpoints::default(), user_agent)
    }

    pub fn with_endpoints(endpoints: LyricsEndpoints, user_agent: &str) -> Self {
        let client = client_builder(user_agent)
            .timeout(Duration::from_secs(6))
            .build()
            .expect("the HTTP client should build from the app's User-Agent");
        Self { client, endpoints }
    }

    /// Search LRCLIB, NetEase Cloud Music, and Lyrics.ovh in priority order.
    /// LRCLIB is the primary provider: exact and cleaned (featured annotations stripped)
    /// queries are resolved first. If LRCLIB returns a match (synced preferred, or plain text),
    /// it is returned without querying secondary providers. NetEase Cloud Music and
    /// Lyrics.ovh serve as progressive fallbacks when LRCLIB has no lyrics.
    pub async fn fetch_with_fallback(&self, query: &LyricsQuery) -> Result<LyricsResult> {
        self.fetch_with_fallback_excluding(query, &[]).await
    }

    async fn try_fetch_lrclib(
        &self,
        answered: &mut bool,
        artist: &str,
        title: &str,
        album: Option<&str>,
        duration_sec: u32,
    ) -> Option<LyricsResult> {
        let fetched = self.fetch_lrclib(artist, title, album, duration_sec).await;
        found(answered, LyricsProvider::LrcLib, fetched)
    }

    async fn try_fetch_netease(
        &self,
        answered: &mut bool,
        artist: &str,
        title: &str,
        duration_sec: u32,
    ) -> Option<LyricsResult> {
        let fetched = self.fetch_netease(artist, title, duration_sec).await;
        found(answered, LyricsProvider::NetEase, fetched)
    }

    async fn try_fetch_lyrics_ovh(
        &self,
        answered: &mut bool,
        artist: &str,
        title: &str,
    ) -> Option<LyricsResult> {
        let fetched = self.fetch_lyrics_ovh(artist, title).await;
        found(answered, LyricsProvider::LyricsOvh, fetched)
    }

    /// Like `fetch_with_fallback`, but skips any providers specified in `excluded_providers` (#1581).
    pub async fn fetch_with_fallback_excluding(
        &self,
        query: &LyricsQuery,
        excluded_providers: &[LyricsProvider],
    ) -> Result<LyricsResult> {
        let cleaned_artist = clean_featured_artist(&query.artist);
        let cleaned_title = clean_featured_title(&query.title);
        let has_cleaned = cleaned_artist != query.artist || cleaned_title != query.title;
        let mut answered = false;

        // 1. Try LRCLIB (primary provider)
        if !excluded_providers.contains(&LyricsProvider::LrcLib) {
            let mut lrclib_plain: Option<LyricsResult> = None;

            // 1a. Exact artist & title with album
            if let Some(res) = self
                .try_fetch_lrclib(
                    &mut answered,
                    &query.artist,
                    &query.title,
                    query.album.as_deref(),
                    query.duration_sec,
                )
                .await
            {
                if res.is_synced {
                    return Ok(res);
                }
                lrclib_plain = Some(res);
            }

            // 1b. Exact artist & title without album
            if query.album.is_some() {
                if let Some(res) = self
                    .try_fetch_lrclib(
                        &mut answered,
                        &query.artist,
                        &query.title,
                        None,
                        query.duration_sec,
                    )
                    .await
                {
                    if res.is_synced {
                        return Ok(res);
                    }
                    if lrclib_plain.is_none() {
                        lrclib_plain = Some(res);
                    }
                }
            }

            // 1c. Cleaned artist/title variants if annotations were present
            if has_cleaned {
                if let Some(res) = self
                    .try_fetch_lrclib(
                        &mut answered,
                        &cleaned_artist,
                        &cleaned_title,
                        query.album.as_deref(),
                        query.duration_sec,
                    )
                    .await
                {
                    if res.is_synced {
                        return Ok(res);
                    }
                    if lrclib_plain.is_none() {
                        lrclib_plain = Some(res);
                    }
                }

                if query.album.is_some() {
                    if let Some(res) = self
                        .try_fetch_lrclib(
                            &mut answered,
                            &cleaned_artist,
                            &cleaned_title,
                            None,
                            query.duration_sec,
                        )
                        .await
                    {
                        if res.is_synced {
                            return Ok(res);
                        }
                        if lrclib_plain.is_none() {
                            lrclib_plain = Some(res);
                        }
                    }
                }
            }

            // LRCLIB is prioritized: if any LRCLIB match was found, return it
            if let Some(res) = lrclib_plain {
                return Ok(res);
            }
        }

        // 2. Try NetEase Cloud Music (secondary provider)
        if !excluded_providers.contains(&LyricsProvider::NetEase) {
            let mut netease_plain: Option<LyricsResult> = None;

            if let Some(res) = self
                .try_fetch_netease(
                    &mut answered,
                    &query.artist,
                    &query.title,
                    query.duration_sec,
                )
                .await
            {
                if res.is_synced {
                    return Ok(res);
                }
                netease_plain = Some(res);
            }

            if has_cleaned {
                if let Some(res) = self
                    .try_fetch_netease(
                        &mut answered,
                        &cleaned_artist,
                        &cleaned_title,
                        query.duration_sec,
                    )
                    .await
                {
                    if res.is_synced {
                        return Ok(res);
                    }
                    if netease_plain.is_none() {
                        netease_plain = Some(res);
                    }
                }
            }

            if let Some(res) = netease_plain {
                return Ok(res);
            }
        }

        // 3. Try Lyrics.ovh fallback (tertiary provider, plain text)
        if !excluded_providers.contains(&LyricsProvider::LyricsOvh) {
            if let Some(res) = self
                .try_fetch_lyrics_ovh(&mut answered, &query.artist, &query.title)
                .await
            {
                return Ok(res);
            }

            if has_cleaned {
                if let Some(res) = self
                    .try_fetch_lyrics_ovh(&mut answered, &cleaned_artist, &cleaned_title)
                    .await
                {
                    return Ok(res);
                }
            }
        }

        let asked_any = [
            LyricsProvider::LrcLib,
            LyricsProvider::NetEase,
            LyricsProvider::LyricsOvh,
        ]
        .iter()
        .any(|p| !excluded_providers.contains(p));
        if asked_any && !answered {
            return Err(ProvidersUnreachable.into());
        }
        Err(anyhow!("no lyrics found on any online provider"))
    }

    /// Legacy convenience wrapper preserving the previous string-only signature.
    pub async fn fetch_lyrics(
        &self,
        artist: &str,
        title: &str,
        album: &str,
        duration_sec: u32,
    ) -> Result<String> {
        let query = LyricsQuery::new(artist, title)
            .with_album(album)
            .with_duration(duration_sec);
        self.fetch_with_fallback(&query).await.map(|r| r.text)
    }

    pub async fn fetch_lrclib(
        &self,
        artist: &str,
        title: &str,
        album: Option<&str>,
        duration_sec: u32,
    ) -> Result<String> {
        let mut url = format!(
            "{}/api/get?artist_name={}&track_name={}&duration={}",
            self.endpoints.lrclib_base_url.trim_end_matches('/'),
            percent_encoding::utf8_percent_encode(artist, percent_encoding::NON_ALPHANUMERIC),
            percent_encoding::utf8_percent_encode(title, percent_encoding::NON_ALPHANUMERIC),
            duration_sec
        );

        if let Some(alb) = album {
            if !alb.trim().is_empty() {
                url.push_str(&format!(
                    "&album_name={}",
                    percent_encoding::utf8_percent_encode(alb, percent_encoding::NON_ALPHANUMERIC)
                ));
            }
        }

        let response = self.client.get(&url).send().await?;
        if response.status().is_success() {
            let res: LrcLibResponse = response.json().await?;
            if let Some(synced) = res.synced_lyrics {
                if !synced.trim().is_empty() {
                    return Ok(synced);
                }
            }
            if let Some(plain) = res.plain_lyrics {
                if !plain.trim().is_empty() {
                    return Ok(plain);
                }
            }
        }

        Err(anyhow!("LRCLIB returned no lyrics"))
    }

    pub async fn fetch_netease(
        &self,
        artist: &str,
        title: &str,
        duration_sec: u32,
    ) -> Result<String> {
        let query = format!("{artist} {title}");
        let search_url = format!(
            "{}/api/cloudsearch/pc",
            self.endpoints.netease_base_url.trim_end_matches('/')
        );

        let response = self
            .client
            .post(&search_url)
            .header("Referer", "https://music.163.com/")
            .form(&[
                ("s", query.as_str()),
                ("type", "1"),
                ("offset", "0"),
                ("limit", "5"),
            ])
            .send()
            .await?;

        if !response.status().is_success() {
            return Err(anyhow!(
                "NetEase search request failed with status: {}",
                response.status()
            ));
        }

        let res: NetEaseSearchResponse = response.json().await?;
        let songs = res.result.and_then(|r| r.songs).unwrap_or_default();

        if songs.is_empty() {
            return Err(anyhow!("NetEase returned no songs for query"));
        }

        let Some(song) = pick_netease_song(&songs, duration_sec) else {
            return Err(anyhow!("No NetEase candidate within duration tolerance"));
        };

        let lyric_url = format!(
            "{}/api/song/lyric?id={}&lv=1&kv=1&tv=-1",
            self.endpoints.netease_base_url.trim_end_matches('/'),
            song.id
        );

        let lyric_resp = self
            .client
            .get(&lyric_url)
            .header("Referer", "https://music.163.com/")
            .send()
            .await?;

        if !lyric_resp.status().is_success() {
            return Err(anyhow!("NetEase lyric request failed"));
        }

        let lyric_data: NetEaseLyricResponse = lyric_resp.json().await?;
        if let Some(lrc) = lyric_data.lrc {
            if let Some(lyric) = lrc.lyric {
                if !lyric.trim().is_empty() {
                    return Ok(lyric);
                }
            }
        }

        Err(anyhow!("NetEase returned empty lyrics"))
    }

    pub async fn fetch_lyrics_ovh(&self, artist: &str, title: &str) -> Result<String> {
        let url = format!(
            "{}/v1/{}/{}",
            self.endpoints.lyrics_ovh_base_url.trim_end_matches('/'),
            percent_encoding::utf8_percent_encode(artist, percent_encoding::NON_ALPHANUMERIC),
            percent_encoding::utf8_percent_encode(title, percent_encoding::NON_ALPHANUMERIC)
        );

        let response = self.client.get(&url).send().await?;
        if response.status().is_success() {
            let res: LyricsOvhResponse = response.json().await?;
            if let Some(lyrics) = res.lyrics {
                return Ok(lyrics);
            }
        }

        Err(anyhow!("Lyrics.ovh returned no lyrics"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn an_unreachable_provider_is_not_an_answer_with_no_lyrics() {
        // Nothing listens on port 1, so every request fails to connect.
        let endpoints = LyricsEndpoints {
            lrclib_base_url: "http://127.0.0.1:1".into(),
            netease_base_url: "http://127.0.0.1:1".into(),
            lyrics_ovh_base_url: "http://127.0.0.1:1".into(),
        };
        let client = LyricsClient::with_endpoints(endpoints, "test");
        let error = client
            .fetch_with_fallback(&LyricsQuery::new("Artist", "Title"))
            .await
            .unwrap_err();
        assert!(error.is::<ProvidersUnreachable>(), "{error}");
    }

    #[test]
    fn test_clean_featured_title() {
        assert_eq!(
            clean_featured_title("Song Title (feat. Artist)"),
            "Song Title"
        );
        assert_eq!(
            clean_featured_title("Song Title [feat. Artist]"),
            "Song Title"
        );
        assert_eq!(clean_featured_title("Song Title ft. Artist"), "Song Title");
        assert_eq!(clean_featured_title("Plain Song Title"), "Plain Song Title");
    }

    #[test]
    fn test_clean_featured_artist() {
        assert_eq!(
            clean_featured_artist("Nickelback feat. John 5"),
            "Nickelback"
        );
        assert_eq!(clean_featured_artist("Nickelback ft. John 5"), "Nickelback");
        assert_eq!(
            clean_featured_artist("Nickelback (feat. John 5)"),
            "Nickelback"
        );
        assert_eq!(
            clean_featured_artist("Nickelback [feat. John 5]"),
            "Nickelback"
        );
        assert_eq!(
            clean_featured_artist("Nickelback featuring John 5"),
            "Nickelback"
        );
        assert_eq!(clean_featured_artist("Plain Artist"), "Plain Artist");
    }

    #[test]
    fn test_is_synced_lrc() {
        assert!(is_synced_lrc("[00:12.00] Line of lyrics"));
        assert!(is_synced_lrc("[01:23:45] Line of lyrics"));
        assert!(!is_synced_lrc("Plain lyrics line without LRC timestamp"));
        assert!(!is_synced_lrc(""));
        assert!(!is_synced_lrc("[abc]"));
    }

    fn netease_song(id: i64, dt: Option<i64>) -> NetEaseSong {
        NetEaseSong {
            id,
            name: None,
            ar: None,
            dt,
        }
    }

    #[test]
    fn test_pick_netease_song_prefers_closest_duration_within_tolerance() {
        let songs = vec![
            netease_song(1, Some(240_000)),
            netease_song(2, Some(201_000)),
            netease_song(3, Some(205_000)),
        ];
        assert_eq!(pick_netease_song(&songs, 200).map(|s| s.id), Some(2));
    }

    #[test]
    fn test_pick_netease_song_rejects_candidates_outside_tolerance() {
        let songs = vec![netease_song(1, Some(300_000)), netease_song(2, None)];
        assert!(pick_netease_song(&songs, 200).is_none());
    }

    #[test]
    fn test_pick_netease_song_takes_first_when_duration_unknown() {
        let songs = vec![
            netease_song(7, Some(300_000)),
            netease_song(8, Some(200_000)),
        ];
        assert_eq!(pick_netease_song(&songs, 0).map(|s| s.id), Some(7));
    }

    #[test]
    fn test_netease_response_deserialization() {
        let search_json = r#"{"result":{"songs":[{"id":123456,"name":"夜に駆ける","ar":[{"name":"YOASOBI"}],"dt":261013}]},"code":200}"#;
        let search_res: NetEaseSearchResponse = serde_json::from_str(search_json).unwrap();
        let songs = search_res.result.unwrap().songs.unwrap();
        assert_eq!(songs.len(), 1);
        assert_eq!(songs[0].id, 123456);
        assert_eq!(songs[0].name.as_deref(), Some("夜に駆ける"));
        assert_eq!(songs[0].dt, Some(261013));

        let lyric_json =
            r#"{"lrc":{"version":1,"lyric":"[00:01.00]沈むように溶けてゆくように\n"},"code":200}"#;
        let lyric_res: NetEaseLyricResponse = serde_json::from_str(lyric_json).unwrap();
        assert_eq!(
            lyric_res.lrc.unwrap().lyric.as_deref(),
            Some("[00:01.00]沈むように溶けてゆくように\n")
        );
    }

    #[test]
    fn test_deserialize_lrclib_response() {
        let json = r#"{"_id": 123, "syncedLyrics": "[00:01.00] Hello", "plainLyrics": "Hello"}"#;
        let res: LrcLibResponse = serde_json::from_str(json).unwrap();
        assert_eq!(res._id, Some(123));
        assert_eq!(res.synced_lyrics.as_deref(), Some("[00:01.00] Hello"));
        assert_eq!(res.plain_lyrics.as_deref(), Some("Hello"));
    }

    #[tokio::test]
    async fn test_fetch_with_fallback_lrclib_synced_success() {
        use wiremock::matchers::{method, path};
        use wiremock::{Mock, MockServer, ResponseTemplate};

        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/api/get"))
            .and(wiremock::matchers::header("user-agent", "Test/1.0"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "_id": 42,
                "syncedLyrics": "[00:05.00] Synced line",
                "plainLyrics": "Plain line"
            })))
            .mount(&server)
            .await;

        let client = LyricsClient::with_endpoints(
            LyricsEndpoints {
                lrclib_base_url: server.uri(),
                netease_base_url: server.uri(),
                lyrics_ovh_base_url: server.uri(),
            },
            "Test/1.0",
        );

        let query = LyricsQuery::new("Artist", "Track")
            .with_album("Album")
            .with_duration(180);
        let result = client.fetch_with_fallback(&query).await.unwrap();

        assert_eq!(result.provider, LyricsProvider::LrcLib);
        assert!(result.is_synced);
        assert_eq!(result.text, "[00:05.00] Synced line");
    }

    #[tokio::test]
    async fn test_fetch_with_fallback_lrclib_fails_netease_succeeds() {
        use wiremock::matchers::{method, path};
        use wiremock::{Mock, MockServer, ResponseTemplate};

        let server = MockServer::start().await;
        // LRCLIB 404
        Mock::given(method("GET"))
            .and(path("/api/get"))
            .respond_with(ResponseTemplate::new(404))
            .mount(&server)
            .await;

        // NetEase search
        Mock::given(method("POST"))
            .and(path("/api/cloudsearch/pc"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "result": {
                    "songs": [{ "id": 999, "name": "Track", "dt": 180000 }]
                },
                "code": 200
            })))
            .mount(&server)
            .await;

        // NetEase lyrics
        Mock::given(method("GET"))
            .and(path("/api/song/lyric"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "lrc": { "lyric": "[00:10.00] NetEase synced" },
                "code": 200
            })))
            .mount(&server)
            .await;

        let client = LyricsClient::with_endpoints(
            LyricsEndpoints {
                lrclib_base_url: server.uri(),
                netease_base_url: server.uri(),
                lyrics_ovh_base_url: server.uri(),
            },
            "Test/1.0",
        );

        let query = LyricsQuery::new("Artist", "Track")
            .with_album("Album")
            .with_duration(180);
        let result = client.fetch_with_fallback(&query).await.unwrap();

        assert_eq!(result.provider, LyricsProvider::NetEase);
        assert!(result.is_synced);
        assert_eq!(result.text, "[00:10.00] NetEase synced");
    }

    #[tokio::test]
    async fn test_fetch_with_fallback_plain_cascade_prefers_first_available() {
        use wiremock::matchers::{method, path};
        use wiremock::{Mock, MockServer, ResponseTemplate};

        let server = MockServer::start().await;
        // LRCLIB returns plain lyrics only
        Mock::given(method("GET"))
            .and(path("/api/get"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "_id": 1,
                "syncedLyrics": null,
                "plainLyrics": "Only plain lyrics here"
            })))
            .mount(&server)
            .await;

        // NetEase fails
        Mock::given(method("POST"))
            .and(path("/api/cloudsearch/pc"))
            .respond_with(ResponseTemplate::new(404))
            .mount(&server)
            .await;

        // Lyrics.ovh returns plain lyrics
        Mock::given(method("GET"))
            .and(path("/v1/Artist/Track"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "lyrics": "Lyrics.ovh plain text"
            })))
            .mount(&server)
            .await;

        let client = LyricsClient::with_endpoints(
            LyricsEndpoints {
                lrclib_base_url: server.uri(),
                netease_base_url: server.uri(),
                lyrics_ovh_base_url: server.uri(),
            },
            "Test/1.0",
        );

        let query = LyricsQuery::new("Artist", "Track")
            .with_album("Album")
            .with_duration(180);
        let result = client.fetch_with_fallback(&query).await.unwrap();

        // Since no provider returned synced, the first plain-text provider (LRCLIB) wins
        assert_eq!(result.provider, LyricsProvider::LrcLib);
        assert!(!result.is_synced);
        assert_eq!(result.text, "Only plain lyrics here");
    }

    #[tokio::test]
    async fn test_fetch_with_fallback_clean_featured_title_retry() {
        use wiremock::matchers::{method, path, query_param};
        use wiremock::{Mock, MockServer, ResponseTemplate};

        let server = MockServer::start().await;
        // Initial title "Track (feat. Guest)" returns 404 on all providers
        Mock::given(method("GET"))
            .and(path("/api/get"))
            .and(query_param("track_name", "Track (feat. Guest)"))
            .respond_with(ResponseTemplate::new(404))
            .mount(&server)
            .await;

        Mock::given(method("POST"))
            .and(path("/api/cloudsearch/pc"))
            .respond_with(ResponseTemplate::new(404))
            .mount(&server)
            .await;

        Mock::given(method("GET"))
            .and(path("/v1/Artist/Track (feat. Guest)"))
            .respond_with(ResponseTemplate::new(404))
            .mount(&server)
            .await;

        // Cleaned title "Track" succeeds on LRCLIB retry
        Mock::given(method("GET"))
            .and(path("/api/get"))
            .and(query_param("track_name", "Track"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "_id": 77,
                "syncedLyrics": "[00:03.00] Cleaned title synced",
                "plainLyrics": null
            })))
            .mount(&server)
            .await;

        let client = LyricsClient::with_endpoints(
            LyricsEndpoints {
                lrclib_base_url: server.uri(),
                netease_base_url: server.uri(),
                lyrics_ovh_base_url: server.uri(),
            },
            "Test/1.0",
        );

        let query = LyricsQuery::new("Artist", "Track (feat. Guest)")
            .with_album("Album")
            .with_duration(180);
        let result = client.fetch_with_fallback(&query).await.unwrap();

        assert_eq!(result.provider, LyricsProvider::LrcLib);
        assert!(result.is_synced);
        assert_eq!(result.text, "[00:03.00] Cleaned title synced");
    }

    #[tokio::test]
    async fn test_fetch_with_fallback_all_fail_returns_error() {
        use wiremock::matchers::{method, path};
        use wiremock::{Mock, MockServer, ResponseTemplate};

        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/api/get"))
            .respond_with(ResponseTemplate::new(404))
            .mount(&server)
            .await;

        Mock::given(method("POST"))
            .and(path("/api/cloudsearch/pc"))
            .respond_with(ResponseTemplate::new(404))
            .mount(&server)
            .await;

        Mock::given(method("GET"))
            .and(path("/v1/Artist/Track"))
            .respond_with(ResponseTemplate::new(404))
            .mount(&server)
            .await;

        let client = LyricsClient::with_endpoints(
            LyricsEndpoints {
                lrclib_base_url: server.uri(),
                netease_base_url: server.uri(),
                lyrics_ovh_base_url: server.uri(),
            },
            "Test/1.0",
        );

        let query = LyricsQuery::new("Artist", "Track");
        let result = client.fetch_with_fallback(&query).await;
        assert!(result.is_err());
    }

    #[tokio::test]
    async fn test_fetch_with_fallback_excluding_skips_excluded_provider() {
        use wiremock::matchers::{method, path};
        use wiremock::{Mock, MockServer, ResponseTemplate};

        let server = MockServer::start().await;
        // LRCLIB succeeds
        Mock::given(method("GET"))
            .and(path("/api/get"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "syncedLyrics": "[00:01.00] LRCLIB lyrics"
            })))
            .mount(&server)
            .await;

        // NetEase succeeds with synced
        Mock::given(method("POST"))
            .and(path("/api/cloudsearch/pc"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "result": {
                    "songs": [{ "id": 12345, "name": "Track", "dt": 180000 }]
                }
            })))
            .mount(&server)
            .await;

        Mock::given(method("GET"))
            .and(path("/api/song/lyric"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "lrc": { "lyric": "[00:02.00] NetEase lyrics" }
            })))
            .mount(&server)
            .await;

        let client = LyricsClient::with_endpoints(
            LyricsEndpoints {
                lrclib_base_url: server.uri(),
                netease_base_url: server.uri(),
                lyrics_ovh_base_url: server.uri(),
            },
            "Test/1.0",
        );

        let query = LyricsQuery::new("Artist", "Track").with_duration(180);

        // Without exclusion, LRCLIB wins
        let normal = client.fetch_with_fallback(&query).await.unwrap();
        assert_eq!(normal.provider, LyricsProvider::LrcLib);

        // When LRCLIB is excluded, NetEase wins
        let excluded = client
            .fetch_with_fallback_excluding(&query, &[LyricsProvider::LrcLib])
            .await
            .unwrap();
        assert_eq!(excluded.provider, LyricsProvider::NetEase);
        assert_eq!(excluded.text, "[00:02.00] NetEase lyrics");
    }

    #[tokio::test]
    async fn test_fetch_with_fallback_clean_featured_artist_retry() {
        use wiremock::matchers::{method, path, query_param};
        use wiremock::{Mock, MockServer, ResponseTemplate};

        let server = MockServer::start().await;
        // Initial artist "Artist feat. Guest" returns 404 on LRCLIB
        Mock::given(method("GET"))
            .and(path("/api/get"))
            .and(query_param("artist_name", "Artist feat. Guest"))
            .respond_with(ResponseTemplate::new(404))
            .mount(&server)
            .await;

        // Cleaned artist "Artist" succeeds on LRCLIB
        Mock::given(method("GET"))
            .and(path("/api/get"))
            .and(query_param("artist_name", "Artist"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "_id": 88,
                "syncedLyrics": "[00:05.00] Cleaned artist synced",
                "plainLyrics": null
            })))
            .mount(&server)
            .await;

        // NetEase would succeed if queried, but LRCLIB retry should preempt it
        Mock::given(method("POST"))
            .and(path("/api/cloudsearch/pc"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "result": {
                    "songs": [{ "id": 888, "name": "Track", "dt": 180000 }]
                },
                "code": 200
            })))
            .mount(&server)
            .await;

        Mock::given(method("GET"))
            .and(path("/api/song/lyric"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "lrc": { "lyric": "[00:06.00] NetEase should not be reached" },
                "code": 200
            })))
            .mount(&server)
            .await;

        let client = LyricsClient::with_endpoints(
            LyricsEndpoints {
                lrclib_base_url: server.uri(),
                netease_base_url: server.uri(),
                lyrics_ovh_base_url: server.uri(),
            },
            "Test/1.0",
        );

        let query = LyricsQuery::new("Artist feat. Guest", "Track")
            .with_album("Album")
            .with_duration(180);
        let result = client.fetch_with_fallback(&query).await.unwrap();

        assert_eq!(result.provider, LyricsProvider::LrcLib);
        assert!(result.is_synced);
        assert_eq!(result.text, "[00:05.00] Cleaned artist synced");
    }

    #[tokio::test]
    async fn test_fetch_with_fallback_lrclib_plain_preempts_netease() {
        use wiremock::matchers::{method, path};
        use wiremock::{Mock, MockServer, ResponseTemplate};

        let server = MockServer::start().await;
        // LRCLIB returns plain lyrics only
        Mock::given(method("GET"))
            .and(path("/api/get"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "_id": 99,
                "syncedLyrics": null,
                "plainLyrics": "LRCLIB plain lyrics"
            })))
            .mount(&server)
            .await;

        // NetEase returns synced lyrics
        Mock::given(method("POST"))
            .and(path("/api/cloudsearch/pc"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "result": {
                    "songs": [{ "id": 777, "name": "Track", "dt": 180000 }]
                },
                "code": 200
            })))
            .mount(&server)
            .await;

        Mock::given(method("GET"))
            .and(path("/api/song/lyric"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "lrc": { "lyric": "[00:01.00] NetEase synced" },
                "code": 200
            })))
            .mount(&server)
            .await;

        let client = LyricsClient::with_endpoints(
            LyricsEndpoints {
                lrclib_base_url: server.uri(),
                netease_base_url: server.uri(),
                lyrics_ovh_base_url: server.uri(),
            },
            "Test/1.0",
        );

        let query = LyricsQuery::new("Artist", "Track")
            .with_album("Album")
            .with_duration(180);
        let result = client.fetch_with_fallback(&query).await.unwrap();

        // LRCLIB plain match is preferred over NetEase
        assert_eq!(result.provider, LyricsProvider::LrcLib);
        assert!(!result.is_synced);
        assert_eq!(result.text, "LRCLIB plain lyrics");
    }
}
