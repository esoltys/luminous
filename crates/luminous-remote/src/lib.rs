//! Wire-protocol clients and response parsers for remote services.
//!
//! Owns the HTTP/XML/JSON protocol clients (Subsonic/OpenSubsonic, WebDAV,
//! ListenBrainz/CritiqueBrainz, multi-provider Lyrics, MusicBrainz OAuth and Radio
//! Browser), authentication token and signature math, and wire response parsing.
//!
//! Must never depend on `tauri` or `rusqlite` (#1767, epic #1762). App-side
//! SQLite persistence, sync reconciliation, and cover art caching remain in
//! `src-tauri`.
//!
//! Every client takes the `User-Agent` to send from the app: only the app knows
//! its version, and `CARGO_PKG_VERSION` in here is this crate's own (#3105).
//! `fresh_releases` and `listenbrainz_labs` send requests on a client the app built.

pub mod fresh_releases;
mod http;
pub mod lastfm;
pub mod listenbrainz_labs;
pub mod lyrics;
pub mod musicbrainz;
pub mod onedrive;
pub mod radiobrowser;
pub mod range_probe;
pub mod scrobbler;
pub mod subsonic;
pub mod webdav;

pub use scrobbler::SubmitError;
