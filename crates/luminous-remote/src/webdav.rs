//! WebDAV client and PROPFIND XML parser.
//!
//! Provides directory enumeration via WebDAV `PROPFIND` (RFC 4918), connection testing,
//! and HTTP Range byte fetching for remote files without full file downloads.

use crate::http::blocking_client_builder;
use anyhow::{anyhow, Context, Result};
use reqwest::blocking::Client;
use reqwest::header::{HeaderMap, HeaderValue, AUTHORIZATION, RANGE};
use std::time::Duration;

/// An item found during WebDAV directory enumeration.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WebDavItem {
    pub href: String,
    pub is_directory: bool,
    pub content_length: Option<u64>,
    pub last_modified: Option<String>,
    pub etag: Option<String>,
}

/// Removes any `user:pass@` userinfo from a URL, re-serialised in normal form.
/// Unparseable input is returned unchanged.
pub fn strip_url_credentials(url: &str) -> String {
    match reqwest::Url::parse(url) {
        Ok(mut parsed) => {
            let _ = parsed.set_username("");
            let _ = parsed.set_password(None);
            parsed.to_string()
        }
        Err(_) => url.to_string(),
    }
}

/// WebDAV HTTP client.
#[derive(Clone)]
pub struct WebDavClient {
    base_url: String,
    username: Option<String>,
    password: Option<String>,
    client: Client,
}

impl WebDavClient {
    pub fn new(
        base_url: String,
        username: Option<String>,
        password: Option<String>,
        user_agent: &str,
    ) -> Result<Self> {
        let trimmed_url = base_url.trim_end_matches('/').to_string();
        let client = blocking_client_builder(user_agent)
            .timeout(Duration::from_secs(30))
            .build()
            .context("failed to create http client")?;

        Ok(Self {
            base_url: trimmed_url,
            username,
            password,
            client,
        })
    }

    /// Construct authorization headers if credentials are configured.
    fn auth_headers(&self) -> HeaderMap {
        let mut headers = HeaderMap::new();
        if let (Some(u), Some(p)) = (&self.username, &self.password) {
            use base64::Engine;
            let creds = format!("{u}:{p}");
            let encoded = base64::engine::general_purpose::STANDARD.encode(creds);
            if let Ok(val) = HeaderValue::from_str(&format!("Basic {encoded}")) {
                headers.insert(AUTHORIZATION, val);
            }
        }
        headers
    }

    /// Resolve an absolute or relative path to a full URL on this server.
    pub fn build_url(&self, path: &str) -> String {
        let clean_path = if path.starts_with('/') {
            path.to_string()
        } else {
            format!("/{path}")
        };
        format!("{}{clean_path}", self.base_url)
    }

    /// The URL stored as a song's `path`/`url`/`stream_url`: normalised the way
    /// `strip_url_credentials` leaves it, and never carrying credentials. Playback
    /// looks the server's credentials up when it opens the track (#1492).
    pub fn playback_url(&self, path: &str) -> String {
        strip_url_credentials(&self.build_url(path))
    }

    /// Test server connectivity and authentication using PROPFIND with Depth: 0.
    pub fn test_connection(&self) -> Result<bool> {
        let url = self.build_url("");
        let mut headers = self.auth_headers();
        headers.insert("Depth", HeaderValue::from_static("0"));

        let resp = self
            .client
            .request(reqwest::Method::from_bytes(b"PROPFIND").unwrap(), &url)
            .headers(headers)
            .send()
            .context("failed to reach WebDAV server")?;

        if resp.status().is_success() || resp.status().as_u16() == 207 {
            Ok(true)
        } else if resp.status().as_u16() == 401 {
            Err(anyhow!("Authentication failed (HTTP 401 Unauthorized)"))
        } else {
            Err(anyhow!("WebDAV returned HTTP status {}", resp.status()))
        }
    }

    /// List resources under `remote_path` using PROPFIND with Depth: 1.
    pub fn list_directory(&self, remote_path: &str) -> Result<Vec<WebDavItem>> {
        let url = self.build_url(remote_path);
        let mut headers = self.auth_headers();
        headers.insert("Depth", HeaderValue::from_static("1"));
        headers.insert("Content-Type", HeaderValue::from_static("application/xml"));

        let propfind_body = r#"<?xml version="1.0" encoding="utf-8" ?>
<D:propfind xmlns:D="DAV:">
  <D:prop>
    <D:resourcetype/>
    <D:getcontentlength/>
    <D:getlastmodified/>
    <D:getetag/>
  </D:prop>
</D:propfind>"#;

        let resp = self
            .client
            .request(reqwest::Method::from_bytes(b"PROPFIND").unwrap(), &url)
            .headers(headers)
            .body(propfind_body)
            .send()
            .context("failed to execute PROPFIND request")?;

        if !resp.status().is_success() && resp.status().as_u16() != 207 {
            return Err(anyhow!("PROPFIND failed with status {}", resp.status()));
        }

        let xml_text = resp.text().context("failed to read WebDAV response body")?;
        parse_propfind_response(&xml_text)
    }

    /// Fetch a resource's full body — used for small non-audio files (e.g. a
    /// folder-art image found during sync, #1082) where there's no benefit
    /// to `fetch_range`'s partial-probe behavior.
    pub fn fetch_full(&self, url: &str) -> Result<Vec<u8>> {
        let resp = self
            .client
            .get(url)
            .headers(self.auth_headers())
            .send()
            .context("failed to fetch resource")?;

        if !resp.status().is_success() {
            return Err(anyhow!("GET failed with HTTP {}", resp.status()));
        }

        let bytes = resp.bytes().context("failed to read response bytes")?;
        Ok(bytes.to_vec())
    }

    /// Fetch partial bytes via HTTP Range request.
    pub fn fetch_range(&self, url: &str, start: u64, end: u64) -> Result<Vec<u8>> {
        let mut headers = self.auth_headers();
        let range_val = format!("bytes={start}-{end}");
        headers.insert(RANGE, HeaderValue::from_str(&range_val)?);

        let resp = self
            .client
            .get(url)
            .headers(headers)
            .send()
            .context("failed to fetch byte range")?;

        if !resp.status().is_success() && resp.status().as_u16() != 206 {
            return Err(anyhow!("Range request failed with HTTP {}", resp.status()));
        }

        let bytes = resp
            .bytes()
            .context("failed to read range response bytes")?;
        Ok(bytes.to_vec())
    }

    /// Reads past the head probe when the tags don't fit in it; see
    /// [`crate::range_probe::extend_probe_head`].
    #[cfg(test)]
    fn extend_probe_head(&self, url: &str, buf: Vec<u8>, content_length: u64) -> (Vec<u8>, bool) {
        crate::range_probe::extend_probe_head(
            &|start, end| self.fetch_range(url, start, end),
            buf,
            content_length,
        )
    }

    /// Fetches the head byte range and extends it across large tag blocks if needed.
    /// Returns the buffer and a boolean indicating whether the metadata is complete.
    pub fn fetch_probe_head(&self, url: &str, content_length: u64) -> Result<(Vec<u8>, bool)> {
        crate::range_probe::fetch_probe_head(
            &|start, end| self.fetch_range(url, start, end),
            content_length,
        )
    }
}

/// Whether a PROPFIND entry's `href` names the collection that was listed. A
/// `Depth: 1` listing includes the collection itself, which must not be walked
/// again as a child. Servers percent-encode hrefs (`/Alice%20in%20Chains/`) while a
/// saved remote path is typed as-is (`/Alice in Chains`), so compare decoded paths.
pub fn is_listed_collection(item_href: &str, listed_path: &str) -> bool {
    use percent_encoding::percent_decode_str;
    let decode = |p: &str| {
        percent_decode_str(p.trim_end_matches('/'))
            .decode_utf8_lossy()
            .into_owned()
    };
    decode(item_href) == decode(listed_path)
}

/// Parse WebDAV XML PROPFIND multistatus response.
pub fn parse_propfind_response(xml: &str) -> Result<Vec<WebDavItem>> {
    use quick_xml::events::Event;
    use quick_xml::reader::Reader;

    let mut reader = Reader::from_str(xml);
    reader.config_mut().trim_text(true);

    let mut items = Vec::new();
    let mut current_href = String::new();
    let mut current_is_dir = false;
    let mut current_length = None;
    let mut current_mtime = None;
    let mut current_etag = None;

    let mut inside_response = false;
    let mut inside_resourcetype = false;
    let mut current_tag = String::new();
    // Accumulates a leaf element's text across however many events it arrives
    // in — quick-xml 0.41 delivers an entity reference (e.g. `&amp;`) as its
    // own `GeneralRef` event, splitting what used to be one `Text` event into
    // `Text` + `GeneralRef` + `Text`. Committed into the matching current_*
    // field only once the leaf element's `End` event confirms it's complete.
    let mut text_buf = String::new();

    let mut buf = Vec::new();

    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(e)) => {
                let name = e.local_name().as_ref().to_string();
                current_tag = name.to_ascii_lowercase();
                text_buf.clear();

                if current_tag == "response" {
                    inside_response = true;
                    current_href.clear();
                    current_is_dir = false;
                    current_length = None;
                    current_mtime = None;
                    current_etag = None;
                } else if current_tag == "resourcetype" {
                    inside_resourcetype = true;
                } else if inside_resourcetype && current_tag == "collection" {
                    current_is_dir = true;
                }
            }
            Ok(Event::Empty(e)) => {
                let name = e.local_name().as_ref().to_string();
                let tag_lower = name.to_ascii_lowercase();
                if inside_resourcetype && tag_lower == "collection" {
                    current_is_dir = true;
                }
            }
            Ok(Event::Text(e)) => {
                if inside_response {
                    // Text content arrives pre-decoded as `&str` — entity
                    // references arrive separately as `GeneralRef` events (below).
                    text_buf.push_str(&e);
                }
            }
            Ok(Event::GeneralRef(e)) => {
                if inside_response {
                    if let Ok(Some(ch)) = e.resolve_char_ref() {
                        text_buf.push(ch);
                    } else {
                        // The five predefined XML entities — a DTD-less WebDAV
                        // PROPFIND response can't define any others.
                        match e.as_ref() {
                            "amp" => text_buf.push('&'),
                            "lt" => text_buf.push('<'),
                            "gt" => text_buf.push('>'),
                            "apos" => text_buf.push('\''),
                            "quot" => text_buf.push('"'),
                            _ => {}
                        }
                    }
                }
            }
            Ok(Event::End(e)) => {
                let name = e.local_name().as_ref().to_string();
                let tag_lower = name.to_ascii_lowercase();

                if inside_response {
                    match tag_lower.as_str() {
                        "href" => {
                            // & is illegal unencoded in a URL path — it's a query-separator.
                            // Re-encode it (and bare spaces) so the href is a valid URL path.
                            current_href = text_buf.replace('&', "%26").replace(' ', "%20");
                        }
                        "getcontentlength" => current_length = text_buf.trim().parse::<u64>().ok(),
                        "getlastmodified" => current_mtime = Some(text_buf.trim().to_string()),
                        "getetag" => current_etag = Some(text_buf.trim().to_string()),
                        _ => {}
                    }
                }
                text_buf.clear();

                if tag_lower == "resourcetype" {
                    inside_resourcetype = false;
                } else if tag_lower == "response" {
                    inside_response = false;
                    if !current_href.is_empty() {
                        items.push(WebDavItem {
                            href: current_href.clone(),
                            is_directory: current_is_dir || current_href.ends_with('/'),
                            content_length: current_length,
                            last_modified: current_mtime.clone(),
                            etag: current_etag.clone(),
                        });
                    }
                }
                current_tag.clear();
            }
            Ok(Event::Eof) => break,
            Ok(_) => {}
            Err(e) => return Err(anyhow!("Error parsing PROPFIND XML: {e}")),
        }
        buf.clear();
    }

    Ok(items)
}

#[cfg(test)]
mod tests {
    #[test]
    fn listed_collection_matches_across_percent_encoding_and_trailing_slash() {
        use super::is_listed_collection;
        assert!(is_listed_collection(
            "/Alice%20in%20Chains/",
            "/Alice in Chains"
        ));
        assert!(is_listed_collection(
            "/Alice%20in%20Chains/",
            "/Alice%20in%20Chains"
        ));
        assert!(is_listed_collection("/music/", "/music"));
        assert!(!is_listed_collection(
            "/Alice%20in%20Chains/Jar%20of%20Flies/",
            "/Alice in Chains"
        ));
    }

    use super::*;

    #[test]
    fn test_parse_propfind_xml() {
        let xml = r#"<?xml version="1.0" encoding="utf-8"?>
<D:multistatus xmlns:D="DAV:">
  <D:response>
    <D:href>/remote.php/webdav/Music/</D:href>
    <D:propstat>
      <D:prop>
        <D:resourcetype><D:collection/></D:resourcetype>
      </D:prop>
      <D:status>HTTP/1.1 200 OK</D:status>
    </D:propstat>
  </D:response>
  <D:response>
    <D:href>/remote.php/webdav/Music/song.mp3</D:href>
    <D:propstat>
      <D:prop>
        <D:resourcetype/>
        <D:getcontentlength>5242880</D:getcontentlength>
        <D:getlastmodified>Wed, 21 Oct 2025 07:28:00 GMT</D:getlastmodified>
        <D:getetag>"abcd1234efgh"</D:getetag>
      </D:prop>
      <D:status>HTTP/1.1 200 OK</D:status>
    </D:propstat>
  </D:response>
</D:multistatus>"#;

        let items = parse_propfind_response(xml).unwrap();
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].href, "/remote.php/webdav/Music/");
        assert!(items[0].is_directory);

        assert_eq!(items[1].href, "/remote.php/webdav/Music/song.mp3");
        assert!(!items[1].is_directory);
        assert_eq!(items[1].content_length, Some(5242880));
        assert_eq!(
            items[1].last_modified.as_deref(),
            Some("Wed, 21 Oct 2025 07:28:00 GMT")
        );
        assert_eq!(items[1].etag.as_deref(), Some("\"abcd1234efgh\""));
    }

    /// Some servers refuse requests without a `User-Agent` (#3105).
    #[tokio::test]
    async fn identifies_itself_to_a_server_that_requires_a_user_agent() {
        use wiremock::matchers::header;
        use wiremock::{Mock, MockServer, ResponseTemplate};

        // Anything without the header matches no mock and gets a 404.
        let server = MockServer::start().await;
        Mock::given(header("user-agent", "Test/1.0"))
            .respond_with(ResponseTemplate::new(207).set_body_string(
                r#"<D:multistatus xmlns:D="DAV:"><D:response><D:href>/song.mp3</D:href></D:response></D:multistatus>"#,
            ))
            .mount(&server)
            .await;

        let base = server.uri();
        let (connected, items, bytes) = tokio::task::spawn_blocking(move || {
            let client = WebDavClient::new(base, None, None, "Test/1.0").unwrap();
            let url = client.build_url("/song.mp3");
            (
                client.test_connection(),
                client.list_directory("/"),
                client.fetch_range(&url, 0, 3),
            )
        })
        .await
        .unwrap();
        assert!(connected.unwrap());
        assert_eq!(items.unwrap().len(), 1);
        assert!(bytes.is_ok(), "{bytes:?}");
    }

    /// A FLAC whose tags sit behind more than the head probe's worth of data used
    /// to lose them entirely (#1493): the probe reads on past a big picture block
    /// and stands in for the padding that follows it instead of downloading it.
    #[tokio::test]
    async fn extend_probe_head_reads_past_the_head_and_skips_padding() {
        use wiremock::matchers::method;
        use wiremock::{Mock, MockServer};

        fn block(kind: u8, last: bool, body: Vec<u8>) -> Vec<u8> {
            let mut out = vec![kind | if last { 0x80 } else { 0 }];
            out.extend_from_slice(&(body.len() as u32).to_be_bytes()[1..]);
            out.extend(body);
            out
        }
        let picture = vec![7u8; 300_000];
        let mut file = b"fLaC".to_vec();
        file.extend(block(0, false, vec![1; 34]));
        file.extend(block(6, false, picture.clone()));
        file.extend(block(1, true, vec![0; 400_000]));
        let metadata_len = file.len();
        file.extend(vec![9u8; 1_000]); // audio frames
        let served = file.clone();

        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .respond_with(move |req: &wiremock::Request| {
                let (start, end) = req
                    .headers
                    .get(wiremock::http::HeaderName::from_static("range"))
                    .and_then(|r| r.to_str().ok())
                    .and_then(|r| r.strip_prefix("bytes="))
                    .and_then(|r| r.split_once('-'))
                    .map(|(s, e)| (s.parse::<usize>().unwrap(), e.parse::<usize>().unwrap()))
                    .unwrap();
                let end = end.min(served.len() - 1);
                wiremock::ResponseTemplate::new(206).set_body_bytes(served[start..=end].to_vec())
            })
            .mount(&server)
            .await;

        let base = server.uri();
        let url = format!("{base}/song.flac");
        let total = file.len() as u64;
        let head = file[..256 * 1024].to_vec();
        let (buf, complete) = tokio::task::spawn_blocking(move || {
            let client = WebDavClient::new(base, None, None, "Test/1.0").unwrap();
            client.extend_probe_head(&url, head, total)
        })
        .await
        .unwrap();

        assert!(
            complete,
            "every tag block was read, so the tail probe is skipped"
        );
        assert_eq!(buf.len(), metadata_len);
        // The picture is relabelled as padding (header byte only), the rest of its
        // body and all of the real padding are zero stand-ins.
        let picture_header = 4 + 4 + 34;
        assert_eq!(buf[picture_header], 1);
        assert_eq!(
            &buf[..picture_header],
            &file[..picture_header],
            "bytes before the picture are untouched"
        );
        let picture_end = picture_header + 4 + 300_000;
        assert!(buf[256 * 1024..picture_end].iter().all(|&b| b == 0));
        assert_eq!(
            server.received_requests().await.unwrap().len(),
            1,
            "one window read finds the block after the picture; nothing else is fetched"
        );
    }

    /// A small block past the head costs one request (a window holding its header,
    /// body and the next header), not a header read plus a body read per block.
    #[tokio::test]
    async fn extend_probe_head_reads_small_blocks_past_the_head_in_one_request() {
        use wiremock::matchers::method;
        use wiremock::{Mock, MockServer};

        fn block(kind: u8, last: bool, body: Vec<u8>) -> Vec<u8> {
            let mut out = vec![kind | if last { 0x80 } else { 0 }];
            out.extend_from_slice(&(body.len() as u32).to_be_bytes()[1..]);
            out.extend(body);
            out
        }
        let mut file = b"fLaC".to_vec();
        file.extend(block(0, false, vec![1; 34]));
        file.extend(block(6, false, vec![7; 270_000]));
        file.extend(block(3, false, vec![2; 2_000]));
        file.extend(block(4, true, vec![3; 3_000]));
        let metadata_len = file.len();
        file.extend(vec![9u8; 50_000]);
        let served = file.clone();

        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .respond_with(move |req: &wiremock::Request| {
                let (start, end) = req
                    .headers
                    .get(wiremock::http::HeaderName::from_static("range"))
                    .and_then(|r| r.to_str().ok())
                    .and_then(|r| r.strip_prefix("bytes="))
                    .and_then(|r| r.split_once('-'))
                    .map(|(s, e)| (s.parse::<usize>().unwrap(), e.parse::<usize>().unwrap()))
                    .unwrap();
                let end = end.min(served.len() - 1);
                wiremock::ResponseTemplate::new(206).set_body_bytes(served[start..=end].to_vec())
            })
            .mount(&server)
            .await;

        let base = server.uri();
        let url = format!("{base}/song.flac");
        let total = file.len() as u64;
        let head = file[..256 * 1024].to_vec();
        let expected = file[256 * 1024..metadata_len].to_vec();
        let (buf, complete) = tokio::task::spawn_blocking(move || {
            let client = WebDavClient::new(base, None, None, "Test/1.0").unwrap();
            client.extend_probe_head(&url, head, total)
        })
        .await
        .unwrap();

        assert!(complete);
        assert!(buf.len() >= metadata_len);
        let picture_end = 4 + 4 + 34 + 4 + 270_000;
        assert_eq!(
            &buf[picture_end..metadata_len],
            &expected[picture_end - 256 * 1024..]
        );
        assert_eq!(server.received_requests().await.unwrap().len(), 1);
    }

    #[test]
    fn test_playback_url_never_embeds_credentials() {
        let client = WebDavClient::new(
            "http://127.0.0.1:8080".to_string(),
            Some("test".to_string()),
            Some("test".to_string()),
            "Test/1.0",
        )
        .unwrap();

        assert_eq!(
            client.playback_url("/Music/song.mp3"),
            "http://127.0.0.1:8080/Music/song.mp3"
        );
    }

    #[test]
    fn test_strip_url_credentials() {
        assert_eq!(
            strip_url_credentials("http://u:p%40ss@host:8080/a b/c.mp3"),
            "http://host:8080/a%20b/c.mp3"
        );
        assert_eq!(
            strip_url_credentials("https://host/Music/c.mp3"),
            "https://host/Music/c.mp3"
        );
        assert_eq!(strip_url_credentials("not a url"), "not a url");
    }
}
