//! WebDAV integration for Luminous (#1082, #1492, #1767).
//!
//! Protocol mechanics (PROPFIND XML parsing, HTTP range requests, credential stripping)
//! live in [`luminous_remote::webdav`]. This module provides SQLite credential
//! resolution, and adapts the shared Range-request tag probe
//! ([`crate::remote_probe`]) to WebDAV URLs.

use crate::models::{Song, SongSource};
pub use crate::remote_probe::detect_filetype_from_url;
use anyhow::Result;
pub use luminous_remote::webdav::*;

/// The `Authorization: Basic ...` value for a credential-free song URL, from the
/// saved server it belongs to (#1492). Prefers the most specific server when
/// several share a host. `None` when no saved server matches or it has no
/// credentials, so plain HTTP streams are untouched.
pub fn resolve_auth_header(conn: &rusqlite::Connection, song_url: &str) -> Option<String> {
    let mut stmt = conn
        .prepare("SELECT id, url, username FROM webdav_servers")
        .ok()?;
    let servers = stmt
        .query_map([], |r| {
            Ok((
                r.get::<_, i64>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, Option<String>>(2)?,
            ))
        })
        .ok()?;
    let (id, _, user) = servers
        .flatten()
        .filter(|(_, url, _)| crate::collection::song_matches_webdav_server(song_url, url))
        .max_by_key(|(_, url, _)| {
            reqwest::Url::parse(url).map_or(0, |u| u.path().trim_end_matches('/').len())
        })?;
    let user = user?;
    let pass = crate::secrets::read(conn, crate::secrets::Secret::WebDavPassword(id))?;
    use base64::Engine;
    let encoded = base64::engine::general_purpose::STANDARD.encode(format!("{user}:{pass}"));
    Some(format!("Basic {encoded}"))
}

/// Extension trait adding tag probing into `Song` for `WebDavClient`.
pub trait WebDavProbeExt {
    /// Reads a WebDAV file's tags with Range requests; see
    /// [`crate::remote_probe::probe_remote_song`].
    fn probe_song_tags(&self, url: &str, content_length: u64) -> Result<Song>;

    /// Like [`WebDavProbeExt::probe_song_tags`], also returning the top-ranked
    /// embedded picture bytes when present in the probed tag buffer (#1823).
    fn probe_song_tags_with_art(
        &self,
        url: &str,
        content_length: u64,
    ) -> Result<(Song, Option<Vec<u8>>)>;
}

impl WebDavProbeExt for WebDavClient {
    fn probe_song_tags(&self, url: &str, content_length: u64) -> Result<Song> {
        self.probe_song_tags_with_art(url, content_length)
            .map(|(song, _)| song)
    }

    fn probe_song_tags_with_art(
        &self,
        url: &str,
        content_length: u64,
    ) -> Result<(Song, Option<Vec<u8>>)> {
        let file_name = decoded_file_name(url);
        let (mut song, art) = crate::remote_probe::probe_remote_song(
            &|start, end| self.fetch_range(url, start, end),
            &file_name,
            content_length,
            SongSource::WebDav,
        )?;
        song.url = Some(url.to_string());
        song.stream_url = Some(url.to_string());
        Ok((song, art))
    }
}

/// The percent-decoded last path segment of a URL, without its query string.
fn decoded_file_name(url: &str) -> String {
    let clean = url.split('?').next().unwrap_or(url);
    let name = clean.rsplit('/').next().unwrap_or(clean);
    percent_encoding::percent_decode_str(name)
        .decode_utf8_lossy()
        .into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::FileType;

    #[test]
    fn decoded_file_name_strips_query_and_percent_encoding() {
        assert_eq!(
            decoded_file_name("https://h/a%20b/Track%20One.mp3?x=1"),
            "Track One.mp3"
        );
    }

    #[test]
    fn test_resolve_auth_header_uses_the_matching_servers_credentials() {
        let conn = rusqlite::Connection::open_in_memory().unwrap();
        conn.execute_batch(
            "CREATE TABLE webdav_servers (id INTEGER PRIMARY KEY, url TEXT, username TEXT, password TEXT);
             INSERT INTO webdav_servers (url, username, password) VALUES ('http://nas/dav', 'a', 'b');
             INSERT INTO webdav_servers (url, username, password) VALUES ('http://nas/dav/kids', 'c', 'd');
             INSERT INTO webdav_servers (url, username, password) VALUES ('http://open/dav', NULL, NULL);",
        )
        .unwrap();
        // base64("a:b") / base64("c:d")
        assert_eq!(
            resolve_auth_header(&conn, "http://nas/dav/x.mp3").as_deref(),
            Some("Basic YTpi")
        );
        assert_eq!(
            resolve_auth_header(&conn, "http://nas/dav/kids/x.mp3").as_deref(),
            Some("Basic Yzpk")
        );
        assert_eq!(resolve_auth_header(&conn, "http://open/dav/x.mp3"), None);
        assert_eq!(resolve_auth_header(&conn, "http://other/x.mp3"), None);
    }

    #[test]
    fn test_detect_filetype_from_url() {
        assert_eq!(
            detect_filetype_from_url("https://example.com/music/test.flac?auth=token"),
            FileType::Flac
        );
        assert_eq!(
            detect_filetype_from_url("/files/album/track01.mp3"),
            FileType::Mp3
        );
        assert_eq!(
            detect_filetype_from_url("/files/album/unknown.xyz"),
            FileType::Unknown
        );
        // No decoder, so remote scans must skip them as local ones do (#3073).
        for ext in ["wv", "ape", "mpc", "tta", "dsf", "dff", "asf", "wma"] {
            assert_eq!(
                detect_filetype_from_url(&format!("/files/album/track.{ext}")),
                FileType::Unknown,
                ".{ext}"
            );
        }
    }

    /// rclone encodes `&` in directory names as `&amp;` in the XML response body.
    /// `quick-xml`'s `unescape()` converts `&amp;` → `&`, which is illegal unencoded
    /// in a URL path (it is treated as a query-string separator). The parser must
    /// re-encode it as `%26` so the resulting href is a valid URL path component.
    #[test]
    fn test_parse_propfind_xml_amp_in_href_is_reencoded() {
        let xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<D:multistatus xmlns:D="DAV:">
  <D:response>
    <D:href>/Music/BandCamp/Astropilot%20&amp;%20Crows%20Labyrinth/</D:href>
    <D:propstat>
      <D:prop>
        <D:resourcetype><D:collection/></D:resourcetype>
      </D:prop>
      <D:status>HTTP/1.1 200 OK</D:status>
    </D:propstat>
  </D:response>
  <D:response>
    <D:href>/Music/BandCamp/Astropilot%20&amp;%20Crows%20Labyrinth/track.mp3</D:href>
    <D:propstat>
      <D:prop>
        <D:resourcetype/>
        <D:getcontentlength>1234567</D:getcontentlength>
      </D:prop>
      <D:status>HTTP/1.1 200 OK</D:status>
    </D:propstat>
  </D:response>
</D:multistatus>"#;

        let items = parse_propfind_response(xml).unwrap();
        assert_eq!(items.len(), 2);

        // The & must be re-encoded as %26 — NOT left as a bare &
        assert_eq!(
            items[0].href,
            "/Music/BandCamp/Astropilot%20%26%20Crows%20Labyrinth/"
        );
        assert!(items[0].is_directory);

        assert_eq!(
            items[1].href,
            "/Music/BandCamp/Astropilot%20%26%20Crows%20Labyrinth/track.mp3"
        );
        assert!(!items[1].is_directory);
        assert_eq!(items[1].content_length, Some(1234567));
    }
}
