//! Fetches concise release highlights markdown for the post-update modal (#2691).

use crate::install_format::detect_install_format;
use serde::Serialize;
use std::time::Duration;

const UPDATES_BASE_URL: &str = "https://esoltys.dev/luminous/updates";
const RELEASE_NOTES_URL: &str = "https://github.com/esoltys/luminous/releases";
const FETCH_TIMEOUT: Duration = Duration::from_secs(5);
const MAX_BULLETS: usize = 8;

/// Release highlights payload returned to the frontend update modal.
/// Network, timeout, and parse failures are absorbed and yield an empty
/// `bullets` list so the modal still renders with its fallback message.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct ReleaseHighlights {
    pub version: String,
    pub bullets: Vec<String>,
    pub release_url: String,
}

fn sanitize_token(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty()
        || !trimmed
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-' || c == '_')
    {
        return None;
    }
    Some(trimmed.to_string())
}

fn sanitize_version(version: &str) -> Option<String> {
    sanitize_token(version.trim().trim_start_matches('v'))
}

/// Builds candidate markdown URLs in preference order: exact locale, base
/// language subtag (if regional), and finally the default English file.
pub(crate) fn candidate_urls(version: &str, locale: Option<&str>) -> Vec<String> {
    let mut urls = Vec::new();
    if let Some(clean_locale) = locale.and_then(sanitize_token) {
        let lower = clean_locale.to_ascii_lowercase();
        if lower != "en" && !lower.starts_with("en-") && !lower.starts_with("en_") {
            urls.push(format!("{UPDATES_BASE_URL}/{version}.{clean_locale}.md"));
            if let Some((base, _)) = clean_locale.split_once(['-', '_']) {
                let base_url = format!("{UPDATES_BASE_URL}/{version}.{base}.md");
                if !urls.contains(&base_url) {
                    urls.push(base_url);
                }
            }
        }
    }
    urls.push(format!("{UPDATES_BASE_URL}/{version}.md"));
    urls
}

fn build_user_agent(version: &str, install_format: &str) -> String {
    format!(
        "Luminous/{version} ({}; {}; {install_format})",
        std::env::consts::OS,
        std::env::consts::ARCH,
    )
}

/// Strips basic inline Markdown (`**bold**`, `` `code` ``, `[label](url)`)
/// into plain display text for safe rendering without `innerHTML`.
fn strip_inline_markdown(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let chars: Vec<char> = input.chars().collect();
    let mut i = 0;

    while i < chars.len() {
        // [label](url) -> label
        if chars[i] == '[' {
            if let Some(close_bracket) = chars[i + 1..].iter().position(|&c| c == ']') {
                let label_end = i + 1 + close_bracket;
                if label_end + 1 < chars.len() && chars[label_end + 1] == '(' {
                    if let Some(close_paren) = chars[label_end + 2..].iter().position(|&c| c == ')')
                    {
                        for &c in &chars[i + 1..label_end] {
                            out.push(c);
                        }
                        i = label_end + 2 + close_paren + 1;
                        continue;
                    }
                }
            }
        }

        // ** or __ or `
        if i + 1 < chars.len()
            && ((chars[i] == '*' && chars[i + 1] == '*')
                || (chars[i] == '_' && chars[i + 1] == '_'))
        {
            i += 2;
            continue;
        }
        if chars[i] == '`' {
            i += 1;
            continue;
        }

        out.push(chars[i]);
        i += 1;
    }

    out.trim().to_string()
}

/// Extracts top-level bullet items (`- ` or `* `) from a markdown document.
pub(crate) fn parse_release_bullets(markdown: &str) -> Vec<String> {
    let mut bullets = Vec::new();
    for line in markdown.lines() {
        let trimmed = line.trim_start();
        let rest = if let Some(r) = trimmed.strip_prefix("- ") {
            r
        } else if let Some(r) = trimmed.strip_prefix("* ") {
            r
        } else {
            continue;
        };
        let cleaned = strip_inline_markdown(rest);
        if !cleaned.is_empty() {
            bullets.push(cleaned);
            if bullets.len() >= MAX_BULLETS {
                break;
            }
        }
    }
    bullets
}

async fn fetch_markdown(client: &reqwest::Client, url: &str) -> Option<String> {
    let resp = client.get(url).send().await.ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let body = resp.text().await.ok()?;
    // Guard against HTML soft-404 pages so localized fallback still runs.
    if body.trim_start().starts_with('<') {
        return None;
    }
    Some(body)
}

/// Fetches hosted markdown highlights for `version` and optional `locale`
/// (`https://esoltys.dev/luminous/updates/<version>.<locale>.md`, falling back
/// to `<version>.md`). All network, timeout, HTTP, and parse failures are
/// absorbed and return an empty `bullets` vec.
#[tauri::command]
pub async fn fetch_release_highlights(
    version: String,
    locale: Option<String>,
) -> Result<ReleaseHighlights, String> {
    let Some(clean_version) = sanitize_version(&version) else {
        return Ok(ReleaseHighlights {
            version,
            bullets: Vec::new(),
            release_url: RELEASE_NOTES_URL.to_string(),
        });
    };

    let install_info = detect_install_format();
    let user_agent = build_user_agent(&clean_version, &install_info.format);
    let Ok(client) = reqwest::Client::builder()
        .timeout(FETCH_TIMEOUT)
        .user_agent(user_agent)
        .build()
    else {
        return Ok(ReleaseHighlights {
            version: clean_version,
            bullets: Vec::new(),
            release_url: RELEASE_NOTES_URL.to_string(),
        });
    };

    let mut bullets = Vec::new();
    for url in candidate_urls(&clean_version, locale.as_deref()) {
        if let Some(body) = fetch_markdown(&client, &url).await {
            bullets = parse_release_bullets(&body);
            break;
        }
    }

    Ok(ReleaseHighlights {
        version: clean_version,
        bullets,
        release_url: RELEASE_NOTES_URL.to_string(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitize_version_strips_v_and_rejects_traversal() {
        assert_eq!(sanitize_version("2026.12.1"), Some("2026.12.1".to_string()));
        assert_eq!(
            sanitize_version("v2026.12.1"),
            Some("2026.12.1".to_string())
        );
        assert_eq!(sanitize_version("../secret"), None);
        assert_eq!(sanitize_version("2026.12.1/foo"), None);
        assert_eq!(sanitize_version(""), None);
    }

    #[test]
    fn parse_release_bullets_extracts_and_cleans_items() {
        let md = "\
# Luminous 2026.12.1

- **New Update Modal:** Shows highlights after upgrading
* Faster `library` scanning on startup
- See [the guide](https://esoltys.dev/luminous/) for details

Regular paragraph ignored.
-   
";
        let bullets = parse_release_bullets(md);
        assert_eq!(
            bullets,
            vec![
                "New Update Modal: Shows highlights after upgrading",
                "Faster library scanning on startup",
                "See the guide for details",
            ]
        );
    }

    #[test]
    fn parse_release_bullets_caps_at_max() {
        let md = (0..12)
            .map(|i| format!("- Item {i}"))
            .collect::<Vec<_>>()
            .join("\n");
        let bullets = parse_release_bullets(&md);
        assert_eq!(bullets.len(), MAX_BULLETS);
        assert_eq!(bullets[0], "Item 0");
        assert_eq!(bullets[7], "Item 7");
    }

    #[test]
    fn build_user_agent_formats_platform_and_install_format() {
        let ua = build_user_agent("2026.12.1", "msix");
        assert!(ua.starts_with("Luminous/2026.12.1 ("));
        assert!(ua.ends_with("; msix)"));
    }

    #[test]
    fn candidate_urls_tries_localized_then_base_then_default() {
        assert_eq!(
            candidate_urls("2026.12.1", Some("fr-FR")),
            vec![
                "https://esoltys.dev/luminous/updates/2026.12.1.fr-FR.md",
                "https://esoltys.dev/luminous/updates/2026.12.1.fr.md",
                "https://esoltys.dev/luminous/updates/2026.12.1.md",
            ]
        );
        assert_eq!(
            candidate_urls("2026.12.1", Some("de")),
            vec![
                "https://esoltys.dev/luminous/updates/2026.12.1.de.md",
                "https://esoltys.dev/luminous/updates/2026.12.1.md",
            ]
        );
        assert_eq!(
            candidate_urls("2026.12.1", Some("en-CA")),
            vec!["https://esoltys.dev/luminous/updates/2026.12.1.md"]
        );
        assert_eq!(
            candidate_urls("2026.12.1", Some("../bad")),
            vec!["https://esoltys.dev/luminous/updates/2026.12.1.md"]
        );
    }
}
