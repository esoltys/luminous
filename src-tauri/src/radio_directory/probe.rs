//! Talking to a station's own server: playlist resolution and connection tests.

use crate::user_error::UserError;
use crate::APP_USER_AGENT;
use anyhow::Result;

/// Maximum size of a remote `.pls`/`.m3u`/`.m3u8` playlist file fetched when
/// resolving a custom station URL (1 MiB).
pub(super) const MAX_REMOTE_PLAYLIST_BYTES: usize = 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedStationUrl {
    pub stream_url: String,
    pub title: Option<String>,
}

pub(super) fn playlist_extension_kind(
    url: &reqwest::Url,
) -> Option<luminous_metadata::playlist::PlaylistFormat> {
    let path = url.path().to_ascii_lowercase();
    if path.ends_with(".pls") {
        Some(luminous_metadata::playlist::PlaylistFormat::Pls)
    } else if path.ends_with(".m3u8") {
        Some(luminous_metadata::playlist::PlaylistFormat::M3u8)
    } else if path.ends_with(".m3u") {
        Some(luminous_metadata::playlist::PlaylistFormat::M3u)
    } else {
        None
    }
}

pub(super) fn classify_playlist_content_type(
    content_type: Option<&str>,
    url_format: luminous_metadata::playlist::PlaylistFormat,
) -> Result<luminous_metadata::playlist::PlaylistFormat> {
    use luminous_metadata::playlist::PlaylistFormat;
    let Some(raw_ct) = content_type else {
        return Ok(url_format);
    };
    let mime = raw_ct
        .split(';')
        .next()
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase();
    if mime.is_empty() {
        return Ok(url_format);
    }
    match mime.as_str() {
        "audio/x-scpls" | "audio/scpls" | "application/pls+xml" => Ok(PlaylistFormat::Pls),
        "audio/x-mpegurl"
        | "audio/mpegurl"
        | "application/vnd.apple.mpegurl"
        | "application/x-mpegurl" => Ok(PlaylistFormat::M3u),
        "text/plain" | "application/octet-stream" => Ok(url_format),
        _ => anyhow::bail!("URL returned unexpected Content-Type '{mime}' instead of a playlist"),
    }
}

/// The client for requests to a station's own server. Identifies itself the way
/// playback does, so a station is tested as it will be played (#2982).
pub(super) fn station_client(timeout: std::time::Duration) -> reqwest::Result<reqwest::Client> {
    reqwest::Client::builder()
        .user_agent(APP_USER_AGENT)
        .timeout(timeout)
        .build()
}

/// Resolves a user-supplied station URL. If the URL points to a `.pls`, `.m3u`,
/// or `.m3u8` playlist, fetches it, validates `Content-Type`, and extracts the
/// first `http(s)://` stream URL (#2009). Direct stream URLs are validated and
/// returned without fetching.
pub async fn resolve_station_url(raw_url: &str, online: bool) -> Result<ResolvedStationUrl> {
    let needs_fetch = reqwest::Url::parse(raw_url.trim())
        .is_ok_and(|url| playlist_extension_kind(&url).is_some());
    if needs_fetch && !online {
        anyhow::bail!(UserError::Offline);
    }
    let client = station_client(std::time::Duration::from_secs(15))?;
    resolve_station_url_with_client(&client, raw_url).await
}

pub async fn resolve_station_url_with_client(
    client: &reqwest::Client,
    raw_url: &str,
) -> Result<ResolvedStationUrl> {
    let trimmed = raw_url.trim();
    let parsed_url =
        reqwest::Url::parse(trimmed).map_err(|e| anyhow::anyhow!("Invalid station URL: {e}"))?;
    if !matches!(parsed_url.scheme(), "http" | "https") {
        anyhow::bail!(UserError::StationUrlInvalid);
    }

    let Some(url_format) = playlist_extension_kind(&parsed_url) else {
        return Ok(ResolvedStationUrl {
            stream_url: trimmed.to_string(),
            title: None,
        });
    };

    let resp = client
        .get(parsed_url.clone())
        .send()
        .await
        .map_err(|e| anyhow::anyhow!("Failed to fetch playlist URL: {e}"))?;
    if !resp.status().is_success() {
        anyhow::bail!("Playlist URL returned HTTP {}", resp.status().as_u16());
    }

    let final_url = resp.url().clone();
    let ct = resp
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .map(str::to_string);
    let format = classify_playlist_content_type(ct.as_deref(), url_format)?;
    let body = read_bounded_playlist_body(resp).await?;

    // HLS `.m3u8` playlists are live segment/variant manifests, not static M3U
    // station lists — preserve the playlist URL so `HlsLiveSource` handles it.
    if matches!(
        format,
        luminous_metadata::playlist::PlaylistFormat::M3u
            | luminous_metadata::playlist::PlaylistFormat::M3u8
    ) && crate::hls::playlist::looks_like_hls(&body)
    {
        return Ok(ResolvedStationUrl {
            stream_url: final_url.to_string(),
            title: None,
        });
    }

    let tracks = match format {
        luminous_metadata::playlist::PlaylistFormat::Pls => {
            luminous_metadata::playlist::parse_pls(&body)
        }
        luminous_metadata::playlist::PlaylistFormat::M3u
        | luminous_metadata::playlist::PlaylistFormat::M3u8 => {
            luminous_metadata::playlist::parse_m3u(&body)
        }
        luminous_metadata::playlist::PlaylistFormat::Xspf => {
            luminous_metadata::playlist::parse_xspf(&body)?.tracks
        }
    };

    for track in tracks {
        let candidate = if luminous_metadata::playlist::is_http_url(&track.path_or_url) {
            track.path_or_url
        } else if let Ok(joined) = parsed_url.join(&track.path_or_url) {
            if matches!(joined.scheme(), "http" | "https") {
                joined.to_string()
            } else {
                continue;
            }
        } else {
            continue;
        };
        return Ok(ResolvedStationUrl {
            stream_url: candidate,
            title: track.title,
        });
    }

    anyhow::bail!("No stream URL found in playlist")
}

/// Result of probing a radio station's stream or playlist URL (#2393).
#[derive(Debug, Clone, serde::Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct RadioConnectionTestResult {
    pub ok: bool,
    pub status: Option<u16>,
    pub resolved_url: String,
    pub content_type: Option<String>,
    pub bitrate: Option<u32>,
    pub station_name: Option<String>,
    pub error: Option<String>,
}

impl RadioConnectionTestResult {
    fn failure(resolved_url: String, station_name: Option<String>, error: String) -> Self {
        Self {
            ok: false,
            status: None,
            resolved_url,
            content_type: None,
            bitrate: None,
            station_name,
            error: Some(error),
        }
    }
}

/// Resolves a station URL (including `.pls`/`.m3u`/`.m3u8` playlists) and probes
/// the resulting stream with a short-timeout `GET`, reading only status and
/// headers without buffering the audio stream (#2393).
pub async fn test_station_url(raw_url: &str, online: bool) -> Result<RadioConnectionTestResult> {
    if !online {
        anyhow::bail!(UserError::Offline);
    }
    let client = match station_client(std::time::Duration::from_secs(8)) {
        Ok(c) => c,
        Err(e) => {
            return Ok(RadioConnectionTestResult::failure(
                raw_url.trim().to_string(),
                None,
                e.to_string(),
            ));
        }
    };
    Ok(test_station_url_with_client(&client, raw_url).await)
}

/// Testable implementation of [`test_station_url`] using a caller-supplied client.
pub async fn test_station_url_with_client(
    client: &reqwest::Client,
    raw_url: &str,
) -> RadioConnectionTestResult {
    let trimmed = raw_url.trim().to_string();
    let resolved = match resolve_station_url_with_client(client, &trimmed).await {
        Ok(r) => r,
        Err(e) => {
            return RadioConnectionTestResult::failure(trimmed, None, e.to_string());
        }
    };

    let resp = match client
        .get(&resolved.stream_url)
        .header("Icy-MetaData", "1")
        .send()
        .await
    {
        Ok(r) => r,
        Err(e) => {
            return RadioConnectionTestResult::failure(
                resolved.stream_url,
                resolved.title,
                e.to_string(),
            );
        }
    };

    let status = resp.status().as_u16();
    let final_url = resp.url().clone();
    let content_type = resp
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .map(|s| s.split(';').next().unwrap_or(s).trim().to_string())
        .filter(|s| !s.is_empty());
    let bitrate = resp
        .headers()
        .get("icy-br")
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.trim().parse::<u32>().ok());
    let station_name = resp
        .headers()
        .get("icy-name")
        .and_then(|v| v.to_str().ok())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .or(resolved.title);

    let is_html = content_type
        .as_deref()
        .is_some_and(|ct| ct.eq_ignore_ascii_case("text/html"));
    let mut ok = resp.status().is_success() && !is_html;
    let mut error = if !resp.status().is_success() {
        Some(format!("Server returned HTTP {status}"))
    } else if is_html {
        Some("URL returned an HTML page instead of an audio stream".to_string())
    } else {
        None
    };

    let maybe_hls = ok
        && (content_type
            .as_deref()
            .is_some_and(crate::hls::is_playlist_mime)
            || crate::hls::has_m3u8_extension(final_url.as_ref()));
    if maybe_hls {
        if let Ok(body) = read_bounded_playlist_body(resp).await {
            if crate::hls::playlist::looks_like_hls(&body) {
                if let Err(hls_err) = validate_hls_playlist(client, &body, &final_url).await {
                    ok = false;
                    error = Some(hls_err);
                }
            }
        }
    }

    RadioConnectionTestResult {
        ok,
        status: Some(status),
        resolved_url: resolved.stream_url,
        content_type,
        bitrate,
        station_name,
        error,
    }
}

pub(super) async fn read_bounded_playlist_body(resp: reqwest::Response) -> Result<String> {
    if let Some(len) = resp.content_length() {
        if len > MAX_REMOTE_PLAYLIST_BYTES as u64 {
            anyhow::bail!("Playlist response exceeds maximum size");
        }
    }
    let bytes = resp
        .bytes()
        .await
        .map_err(|e| anyhow::anyhow!("Failed to read playlist response: {e}"))?;
    if bytes.len() > MAX_REMOTE_PLAYLIST_BYTES {
        anyhow::bail!("Playlist response exceeds maximum size");
    }
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

pub(super) async fn validate_hls_playlist(
    client: &reqwest::Client,
    body: &str,
    base: &reqwest::Url,
) -> std::result::Result<(), String> {
    let label = base.as_str();
    match crate::hls::playlist::parse(body, base)? {
        crate::hls::playlist::Playlist::Media(media) => crate::hls::check_supported(&media, label),
        crate::hls::playlist::Playlist::Master(master) => {
            let prefer_lc = !luminous_audio::decodes_full_he_aac();
            let variant_url =
                crate::hls::playlist::choose_variant(&master, prefer_lc).ok_or_else(|| {
                    "None of this HLS stream's variants uses AAC or MP3 audio".to_string()
                })?;
            if let Ok(resp) = client.get(variant_url.clone()).send().await {
                if resp.status().is_success() {
                    if let Ok(variant_body) = read_bounded_playlist_body(resp).await {
                        if let Ok(crate::hls::playlist::Playlist::Media(media)) =
                            crate::hls::playlist::parse(&variant_body, &variant_url)
                        {
                            crate::hls::check_supported(&media, label)?;
                        }
                    }
                }
            }
            Ok(())
        }
    }
}
