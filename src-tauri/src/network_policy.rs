//! The master Online/Offline switch, for anything about to use the network.

/// Master Online/Offline toggle. When `false`, Luminous must make no requests
/// to third-party internet services (art, lyrics, bios, ListenBrainz,
/// MusicBrainz, update checks). Subsonic/WebDAV libraries are the user's own
/// servers and are exempt. Defaults to enabled: absent means "never turned off".
pub fn is_online_enabled(conn: &rusqlite::Connection) -> bool {
    let stored: Option<String> = conn
        .query_row(
            "SELECT value FROM app_state WHERE key = 'context_enrichment_enabled'",
            [],
            |row| row.get(0),
        )
        .ok();
    stored.map(|v| v != "false").unwrap_or(true)
}

/// [`is_online_enabled`] for callers that hold the database, not a connection.
/// An unreadable database counts as Offline.
pub fn is_online(db: &crate::db::Database) -> bool {
    db.pool.get().is_ok_and(|conn| is_online_enabled(&conn))
}
