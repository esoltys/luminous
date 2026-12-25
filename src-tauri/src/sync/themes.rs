//! Custom themes in `app_state['custom_themes']`, synced one theme at a time.

use super::record_best_effort;
use anyhow::Result;
use luminous_sync::LocalChange;
use rusqlite::{params, Connection, OptionalExtension};

/// Parses a JSON-encoded `custom_themes` array from `app_state`, returning an
/// empty vector if the JSON is empty or malformed.
pub(crate) fn parse_custom_themes(raw: &str) -> Vec<luminous_sync::ThemeSnapshot> {
    if raw.trim().is_empty() {
        return Vec::new();
    }
    serde_json::from_str::<Vec<luminous_sync::ThemeSnapshot>>(raw).unwrap_or_else(|e| {
        log::warn!("Failed to parse custom_themes JSON for sync: {e}");
        Vec::new()
    })
}

/// Upserts or removes a single custom theme by ID in `app_state['custom_themes']`,
/// preserving all other custom themes on this machine.
pub(crate) fn apply_custom_theme_change(
    conn: &Connection,
    theme_id: &str,
    theme: Option<&luminous_sync::ThemeSnapshot>,
) -> Result<()> {
    let existing_raw: Option<String> = conn
        .query_row(
            "SELECT value FROM app_state WHERE key = 'custom_themes'",
            [],
            |r| r.get(0),
        )
        .optional()?;
    let mut themes = existing_raw
        .as_deref()
        .map(parse_custom_themes)
        .unwrap_or_default();
    match theme {
        Some(snap) => {
            if let Some(slot) = themes.iter_mut().find(|t| t.id == theme_id) {
                *slot = snap.clone();
            } else {
                themes.push(snap.clone());
            }
        }
        None => {
            themes.retain(|t| t.id != theme_id);
        }
    }
    let encoded = serde_json::to_string(&themes)?;
    conn.execute(
        "INSERT OR REPLACE INTO app_state (key, value) VALUES ('custom_themes', ?1)",
        params![encoded],
    )?;
    Ok(())
}

/// Records each theme that differs between the two `custom_themes` arrays as
/// its own change, so edits to different themes on two PCs both survive.
pub(super) fn record_changes(conn: &Connection, previous: Option<&str>, next: &str) {
    let old_map: std::collections::BTreeMap<String, luminous_sync::ThemeSnapshot> = previous
        .map(parse_custom_themes)
        .unwrap_or_default()
        .into_iter()
        .map(|t| (t.id.clone(), t))
        .collect();
    let new_map: std::collections::BTreeMap<String, luminous_sync::ThemeSnapshot> =
        parse_custom_themes(next)
            .into_iter()
            .map(|t| (t.id.clone(), t))
            .collect();

    for (id, new_theme) in &new_map {
        if old_map.get(id) != Some(new_theme) {
            record_best_effort(
                conn,
                LocalChange::SetCustomTheme {
                    theme_id: id.clone(),
                    theme: Some(new_theme.clone()),
                },
            );
        }
    }
    for id in old_map.keys() {
        if !new_map.contains_key(id) {
            record_best_effort(
                conn,
                LocalChange::SetCustomTheme {
                    theme_id: id.clone(),
                    theme: None,
                },
            );
        }
    }
}
