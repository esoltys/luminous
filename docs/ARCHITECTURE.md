# Engine Crates

Moved out of `AGENTS.md`. Each crate in `crates/` is an engine with no Tauri or SQLite dependency; edge modules in `src-tauri/src/` adapt them to the app.

- `crates/luminous-addons` — add-on theme runtime: Ed25519 bundle verification, ChaCha20 decryption, Store entitlement, key cache (DPAPI), in-memory URI scheme asset serving. No `tauri` or `rusqlite` (CI-checked); `commands/addons.rs` maps IPC and events at the edge.
- `crates/luminous-analysis` — offline audio analysis DSP: EBU R128 integrated loudness & true-peak calculation, mono downmixing, RMS waveforms, and 3-band FFT waveform extraction. No `tauri`, `rusqlite`, `reqwest`, or `tokio` (CI-checked); edge modules in `src-tauri` (`loudness.rs`, `waveform.rs`, `band_waveform.rs`) handle SQLite persistence, and their background analysis runs as readers scheduled by `background_reads.rs`.
- `crates/luminous-audio` — the playback engine: Symphonia decode, CPAL output, gapless/crossfade handover, gain chain, spectrum and bass-onset detection. No `tauri`, `rusqlite`, `reqwest`, or `tokio` (CI-checked); remote sources come in through the opener `media_source.rs` injects, and `audio.rs` maps `Song`/`PlayState`/pipeline info at the edge.
- `crates/luminous-devices` — portable players and removable drives: removable-volume detection (Win32 / udisks2), MTP devices (Windows Portable Devices; gvfs or kio-mtp on Linux), default device names, device profiles and the `.luminous-device.json` marker, safe eject. No `tauri`, `rusqlite` or `reqwest` (CI-checked); `devices/` owns the poll thread, `device_profiles` table and `devices-changed` event.
- `crates/luminous-equalizer` — biquad DSP filters (10-band graphic, up-to-20-band parametric with peak/shelf types), and Equalizer APO profile parser/importer. No `tauri`, `rusqlite`, `reqwest`, or `tokio` (CI-checked); presets and persistence stay in `eq_store.rs`.
- `crates/luminous-metadata` — local audio metadata and sidecar parsers: Lofty audio tag read/write, CUE sheet parsing, Dynamic Range meter log parsing, and playlist format import/export (M3U, M3U8, PLS, XSPF). No `tauri`, `rusqlite`, `reqwest`, or `tokio` (CI-checked); `collection/` and `tageditor.rs` adapt to the app's SQLite models.
- `crates/luminous-transcode` — converting library files for portable players: the "can't play" rule against a `DeviceProfile`, size estimates, decode/resample/encode (Opus via vendored libopus; AAC/MP3 via Media Foundation on Windows, `ffmpeg` on `PATH` elsewhere), art downscaling and the host-side transcode cache. No `tauri`, `rusqlite` or `reqwest` (CI-checked); `src-tauri` passes in the cache directory and exposes the encoder capabilities.
- `crates/luminous-remote` — remote wire-protocol clients: Subsonic, WebDAV, ListenBrainz, CritiqueBrainz, Lyrics (LRCLIB/NetEase/Lyrics.ovh), Radio Browser directory. No `tauri` or `rusqlite` (CI-checked); edge modules in `src-tauri` (`subsonic/`, `webdav/`, `scrobbler.rs`, `lyrics.rs`, `radio_directory/`) handle SQLite caching, token persistence, and Tauri events.
- `crates/luminous-sync` — shared library sync engine: versioned sync operations, hybrid logical clock (`Hlc`), pure CRDT/LWW merge rules, optional Argon2id + XChaCha20-Poly1305 end-to-end encryption (`E2eeVault`), and hosted sync client (`SyncEngine`). No `tauri` or `rusqlite` (CI-checked); edge modules in `src-tauri/src/sync/` handle SQLite persistence, local change capture, and applying merged changes.

# Shared database contract

External tools (the Luminous MCP server) read and write columns of the app's SQLite database directly, so a column they rely on is documented here and changes only through a numbered migration in `src-tauri/src/db/migrations/`.

## Compatibility tiers: `min_reader_version` and `min_writer_version`

`schema_version` (a table with one row per applied migration; the schema version is `MAX(version)`) says how new the database is, not whether an older build can still use it. Two integers in `app_state` say that, modelled on ext2's compat / ro_compat / incompat feature flags (#3010). Both are the newest migration of that kind, only ever increase, and a missing row means no restriction.

| Tier | Meaning | `BREAKING` entry | Raises | An older build... |
| --- | --- | --- | --- | --- |
| compat | Additive: a new column or table an older build never touches. | none | nothing | carries on, no warning |
| ro_compat | Data still reads correctly, but writing back what an older build believes it looks like would corrupt it (a change to how playlists or preferences are stored or interpreted). | `Break::Write` | `min_writer_version` | opens it read-only |
| incompat | A table or column was dropped or renamed, or means something else. | `Break::Read` | `min_reader_version` and `min_writer_version` | refuses to show it and asks the user to update |

For app authors: list a migration that is not purely additive in `BREAKING` in `src-tauri/src/db/migrations/mod.rs` and the migration runner raises the floors when it applies it. Ask whether an older build, which has never heard of the change, could do harm by reading (`Break::Read`) or only by writing (`Break::Write`). The check lives in `Database::access()`: a build whose `CURRENT_SCHEMA_VERSION` is below a floor gets `DbAccess::ReadOnly` or `DbAccess::Blocked`, every connection then runs with `PRAGMA query_only`, and the startup code skips everything that exists only to write (scans, background reads, sync schedulers, reconcilers, sidecar files). Builds from before #3010 do not check these keys, so a marked migration protects only against builds that ship this check or later.

Sync holds other PCs to the same rule. Every queued op carries the `min_writer_version` its database had when the change was made, and a compacted snapshot carries the highest one merged into it. A PC on an older build:

- keeps such an op, with its original JSON, in `SyncedState.deferred_ops`, and leaves such a snapshot (and that PC's later files) in OneDrive
- merges them at the start of the first sync after it updates, where they still win or lose by when they were made
- postpones the once-per-install steps that publish preferences, station lists and covers no other PC has, since it can't yet see everything the others have

Stamped data is written as sync schema version 2, which builds from before #3011 refuse rather than misapply; unstamped data stays at version 1. A database opened read-only takes no part in sync. The stamp only protects data written after a `BREAKING` migration, so a change to what a synced op means needs one even if no table changes.

### External readers

External tools (the Luminous MCP server) open the database directly. `min_reader_version` (migration 111, #2854) is their rule too: a reader written against schema N runs

```sql
SELECT CAST(value AS INTEGER) FROM app_state WHERE key = 'min_reader_version';
```

and, if that is greater than N, warns that the database has changed in a way the reader may not handle; otherwise it carries on, however much newer `schema_version` is. It starts at 85; a missing row means a database older than migration 111.

## Settings files (#3407)

The shared settings are also kept as `settings/app.json`, `appearance.json` and `views.json` in the app data folder. `app_state` is the working copy; `src-tauri/src/settings_files.rs` owns the files, the list of which setting goes where, and the rules for merging the two. A new syncable setting needs an entry there (a test fails without one).

## Custom cover art: `POST /covers/custom` (#2856)

Custom covers (#2748) are files in the covers directory plus a filename in the database, and no tool should write either itself: the app downscales the image, names it by content hash, upserts the row, removes the old file and notifies the UI, and only the running app can do the last step. An external tool asks the desktop bridge instead (`127.0.0.1:21849`, or `LUMINOUS_BRIDGE_PORT`; the route is also served under `/api`):

```json
{ "target": { "kind": "playlist", "id": 237 }, "file_path": "C:\\path\\cover.jpg" }
```

- `target` is `{"kind":"playlist","id":N}`, `{"kind":"album","album_key":"…"}`, `{"kind":"artist","key":"name"}` or `{"kind":"radio_station","uuid":"…"}`.
- `file_path` is an absolute path on the machine the app runs on (jpg, jpeg, png, webp, gif or bmp, at most 40 MiB); `null` removes the custom cover. Setting the same image again and clearing an unset cover both succeed.
- Success is `200 {"success":true}`; a bad body, a missing or non-image file, an oversized file or an unknown album is `400 {"error":"…"}`. The response carries no state: the UI reloads on the `cover-art-changed` event.
- A request carrying an `Origin` header is refused with `403`, because the bridge answers every CORS preflight and a web page could otherwise change covers. Non-browser callers send no `Origin`.

## `artist_profiles`

- `artist_key` — the artist name, `COLLATE NOCASE` (migration 83, #2097): one row per artist whatever the casing.
- `country` — added by migration 84 (#2095). An uppercase ISO 3166-1 alpha-2 code (`CA`, `US`, `FI`), or `NULL` when unknown; never a country name, a city or a state. The app fills it from MusicBrainz's artist `country` (falling back to an `area` that is itself a country) only while it is empty, so a value written by hand or by an external tool is never overwritten. It does so when Retrieve Artist Details runs and again whenever the artist's MusicBrainz details are loaded for the Info sidebar (migration 85, #2095): a blank `country` is filled on the profile whose `musicbrainz_artist_id` matches, with a column-scoped write that creates no row and touches no other column. An artist with no profile row, or none carrying that id, is left alone. Writers should store an uppercase two-letter code or `NULL`; the app's own writes normalise anything else to `NULL`. Searchable as `country:ca`.
- `tags` — a JSON array of strings, freeform per artist, with no shared vocabulary table: which tags are allowed (nationality, named awards) and which are not (genre, decade) is policy owned by the MCP server (luminous-mcp#106), not the app (#2096). The app does not filter or drop tags on save. When it saves a tag it rewrites other artists' tags that differ only in case to that spelling, so a writer that bypasses the app (the MCP server) can leave case variants, and must not assume tags it wrote are rewritten. The Genres page lists spellings that differ only by case, accents, spacing or punctuation ("Award-Winning" / "Award Winning") and merges them on request; readers wanting a tag list should case-fold the way `find_artist_tag_near_duplicates` does (`tag_dedupe_key` in `tags.rs`).

## `artist_context_enrichment`

Cache of MusicBrainz and Wikipedia data per MusicBrainz artist id; the app owns it, and readers should treat it as disposable. `country` (migration 85, #2095) is the alpha-2 code MusicBrainz gave the artist, `''` when it has none, and `NULL` for rows cached before the column existed (refetched once). `area_name` is the MusicBrainz area, which may be a city or a state, so it is not a country.
