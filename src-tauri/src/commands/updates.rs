//! Fetches concise release highlights markdown for the post-update modal (#2691).

use crate::install_format::detect_install_format;
use serde::Serialize;
use std::time::Duration;

const UPDATES_BASE_URL: &str = "https://esoltys.dev/luminous/updates";
const RELEASE_NOTES_URL: &str = "https://github.com/esoltys/luminous/releases";
const FETCH_TIMEOUT: Duration = Duration::from_secs(5);
/// Guards the modal against a malformed file. It is not an editorial limit: one
/// file may combine the highlights of several releases.
const MAX_BULLETS: usize = 40;

/// A group of release highlight bullets, optionally introduced by a markdown heading.
/// `release` is set only on the first section of each release in a combined file.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct HighlightSection {
    pub release: Option<String>,
    pub heading: Option<String>,
    pub bullets: Vec<String>,
}

/// Optional localized hero image shown below the update modal heading.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct HeroImage {
    pub url: String,
    pub alt: String,
}

/// Release highlights payload returned to the frontend update modal.
/// Network, timeout, and parse failures are absorbed and yield an empty
/// `sections` list so the modal still renders with its fallback message.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct ReleaseHighlights {
    pub version: String,
    pub hero: Option<HeroImage>,
    pub sections: Vec<HighlightSection>,
    pub release_url: String,
}

impl ReleaseHighlights {
    fn empty(version: String) -> Self {
        Self {
            version,
            hero: None,
            sections: Vec::new(),
            release_url: RELEASE_NOTES_URL.to_string(),
        }
    }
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

enum Heading {
    Release(String),
    Section(String),
}

fn parse_heading(trimmed: &str) -> Option<Heading> {
    let hashes = trimmed.bytes().take_while(|&b| b == b'#').count();
    if !(1..=3).contains(&hashes) {
        return None;
    }
    let after_hashes = &trimmed[hashes..];
    let rest = after_hashes.strip_prefix([' ', '\t'])?;
    let cleaned = strip_inline_markdown(rest);
    if cleaned.is_empty() {
        None
    } else if hashes == 1 {
        Some(Heading::Release(cleaned))
    } else {
        Some(Heading::Section(cleaned))
    }
}

/// Validates and resolves a hero image URL from highlights markdown.
/// Accepts absolute `https://` URLs or safe relative paths under `UPDATES_BASE_URL`.
fn resolve_hero_url(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return None;
    }
    if trimmed.starts_with("https://") {
        return Some(trimmed.to_string());
    }
    if trimmed.starts_with('/') || trimmed.starts_with('\\') || trimmed.contains(':') {
        return None;
    }
    let relative = trimmed.strip_prefix("./").unwrap_or(trimmed);
    if relative.is_empty()
        || relative.contains('\\')
        || relative
            .split('/')
            .any(|seg| seg.is_empty() || seg == "." || seg == "..")
    {
        return None;
    }
    Some(format!("{UPDATES_BASE_URL}/{relative}"))
}

/// Parses a standalone Markdown image line (`![alt](url)`).
fn parse_hero_image(trimmed: &str) -> Option<HeroImage> {
    let rest = trimmed.strip_prefix("![")?;
    let close_bracket = rest.find(']')?;
    let alt = rest[..close_bracket].trim().to_string();
    let after_bracket = rest[close_bracket + 1..].strip_prefix('(')?;
    let close_paren = after_bracket.find(')')?;
    if !after_bracket[close_paren + 1..].trim().is_empty() {
        return None;
    }
    let url = resolve_hero_url(&after_bracket[..close_paren])?;
    Some(HeroImage { url, alt })
}

/// Extracts the first standalone hero image (`![alt](url)`) before `MAX_BULLETS`,
/// release titles (`#`), section headings (`##`–`###`), and top-level bullet items
/// (`- ` or `* `), capping total bullets at `MAX_BULLETS` and omitting any title or
/// heading that has no bullets.
pub(crate) fn parse_release_highlights(
    markdown: &str,
) -> (Option<HeroImage>, Vec<HighlightSection>) {
    let mut hero: Option<HeroImage> = None;
    let mut sections = Vec::new();
    let mut current_release: Option<String> = None;
    let mut current_heading: Option<String> = None;
    let mut current_bullets: Vec<String> = Vec::new();
    let mut total_bullets = 0;

    for line in markdown.lines() {
        let trimmed = line.trim_start();
        if hero.is_none() {
            if let Some(parsed_hero) = parse_hero_image(trimmed) {
                hero = Some(parsed_hero);
                continue;
            }
        }
        if let Some(heading) = parse_heading(trimmed) {
            if !current_bullets.is_empty() {
                sections.push(HighlightSection {
                    release: current_release.take(),
                    heading: current_heading.take(),
                    bullets: std::mem::take(&mut current_bullets),
                });
            }
            match heading {
                Heading::Release(title) => {
                    current_release = Some(title);
                    current_heading = None;
                }
                Heading::Section(title) => current_heading = Some(title),
            }
            continue;
        }

        let rest = if let Some(r) = trimmed.strip_prefix("- ") {
            r
        } else if let Some(r) = trimmed.strip_prefix("* ") {
            r
        } else {
            continue;
        };

        let cleaned = strip_inline_markdown(rest);
        if !cleaned.is_empty() {
            current_bullets.push(cleaned);
            total_bullets += 1;
            if total_bullets >= MAX_BULLETS {
                break;
            }
        }
    }

    if !current_bullets.is_empty() {
        sections.push(HighlightSection {
            release: current_release,
            heading: current_heading,
            bullets: current_bullets,
        });
    }

    (hero, sections)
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
/// absorbed and return an empty `sections` vec.
#[tauri::command]
pub async fn fetch_release_highlights(
    version: String,
    locale: Option<String>,
    state: tauri::State<'_, crate::AppState>,
) -> Result<ReleaseHighlights, String> {
    let Some(clean_version) = sanitize_version(&version) else {
        return Ok(ReleaseHighlights::empty(version));
    };

    if !crate::network_policy::is_online(&state.db) {
        return Ok(ReleaseHighlights::empty(clean_version));
    }

    let install_info = detect_install_format();
    let user_agent = build_user_agent(&clean_version, &install_info.format);
    let Ok(client) = reqwest::Client::builder()
        .timeout(FETCH_TIMEOUT)
        .user_agent(user_agent)
        .build()
    else {
        return Ok(ReleaseHighlights::empty(clean_version));
    };

    let mut hero = None;
    let mut sections = Vec::new();
    for url in candidate_urls(&clean_version, locale.as_deref()) {
        if let Some(body) = fetch_markdown(&client, &url).await {
            (hero, sections) = parse_release_highlights(&body);
            break;
        }
    }

    Ok(ReleaseHighlights {
        version: clean_version,
        hero,
        sections,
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
    fn parse_release_sections_groups_by_heading_and_skips_empty_headings() {
        let md = "\
## Empty Section

## Microsoft Store:
- **Holiday Themes:** Free festive seasonal themes

## All Versions:
* Faster `library` scanning on startup
- See [the guide](https://esoltys.dev/luminous/) for details

Regular paragraph ignored.
-   
";
        let sections = parse_release_highlights(md).1;
        assert_eq!(
            sections,
            vec![
                HighlightSection {
                    release: None,
                    heading: Some("Microsoft Store:".to_string()),
                    bullets: vec!["Holiday Themes: Free festive seasonal themes".to_string()],
                },
                HighlightSection {
                    release: None,
                    heading: Some("All Versions:".to_string()),
                    bullets: vec![
                        "Faster library scanning on startup".to_string(),
                        "See the guide for details".to_string(),
                    ],
                },
            ]
        );
    }

    #[test]
    fn parse_release_sections_handles_unsectioned_bullets() {
        let md = "- First item\n- Second item\n";
        let sections = parse_release_highlights(md).1;
        assert_eq!(
            sections,
            vec![HighlightSection {
                release: None,
                heading: None,
                bullets: vec!["First item".to_string(), "Second item".to_string()],
            }]
        );
    }

    #[test]
    fn parse_release_sections_keeps_release_titles_in_combined_files() {
        let md = "\
# 2026.12 Update 3

## All Versions

* Minor bug fixes

# 2026.12 Update 2

# 2026.12 Update 1

## Microsoft Store

* Holiday themes

## All Versions

* Four new languages
";
        let section = |release: Option<&str>, heading: &str, bullet: &str| HighlightSection {
            release: release.map(str::to_string),
            heading: Some(heading.to_string()),
            bullets: vec![bullet.to_string()],
        };
        assert_eq!(
            parse_release_highlights(md).1,
            vec![
                section(Some("2026.12 Update 3"), "All Versions", "Minor bug fixes"),
                section(
                    Some("2026.12 Update 1"),
                    "Microsoft Store",
                    "Holiday themes"
                ),
                section(None, "All Versions", "Four new languages"),
            ]
        );
    }

    #[test]
    fn parse_release_sections_caps_total_bullets_at_max() {
        let mut lines = vec!["## First".to_string()];
        for i in 0..3 {
            lines.push(format!("- Item {i}"));
        }
        lines.push("## Second".to_string());
        for i in 3..MAX_BULLETS + 2 {
            lines.push(format!("- Item {i}"));
        }
        lines.push("## Overflow".to_string());
        lines.push("- Overflow item".to_string());

        let sections = parse_release_highlights(&lines.join("\n")).1;
        assert_eq!(sections.len(), 2);
        assert_eq!(sections[0].bullets.len(), 3);
        assert_eq!(sections[1].bullets.len(), MAX_BULLETS - 3);
    }

    #[test]
    fn build_user_agent_formats_platform_and_install_format() {
        let ua = build_user_agent("2026.12.1", "msix");
        assert!(ua.starts_with("Luminous/2026.12.1 ("));
        assert!(ua.ends_with("; msix)"));
    }

    #[test]
    fn parse_release_highlights_extracts_first_valid_hero_image() {
        let md = "\
![Festive themes in Luminous](2026.12.3.png)
![Ignored second image](second.png)

## All Versions:
- Holiday themes
";
        let (hero, sections) = parse_release_highlights(md);
        assert_eq!(
            hero,
            Some(HeroImage {
                url: "https://esoltys.dev/luminous/updates/2026.12.3.png".to_string(),
                alt: "Festive themes in Luminous".to_string(),
            })
        );
        assert_eq!(sections.len(), 1);
    }

    #[test]
    fn parse_release_highlights_supports_absolute_https_and_rejects_unsafe_urls() {
        assert_eq!(
            resolve_hero_url("https://esoltys.dev/luminous/updates/hero.webp"),
            Some("https://esoltys.dev/luminous/updates/hero.webp".to_string())
        );
        assert_eq!(
            resolve_hero_url("./fr/2026.12.3.png"),
            Some("https://esoltys.dev/luminous/updates/fr/2026.12.3.png".to_string())
        );
        assert_eq!(resolve_hero_url("http://example.com/hero.png"), None);
        assert_eq!(resolve_hero_url("javascript:alert(1)"), None);
        assert_eq!(resolve_hero_url("data:image/png;base64,abc"), None);
        assert_eq!(resolve_hero_url("../secret.png"), None);
        assert_eq!(resolve_hero_url("/abs.png"), None);
        assert_eq!(resolve_hero_url("a\\b.png"), None);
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
