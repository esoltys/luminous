//! Failures the user is expected to hit and can do something about.
//!
//! A command returns one as its `Err` string: JSON `{ "code": ..., ...details }`,
//! which the UI turns into a translated message (`src/lib/utils/actionError.ts`).
//! Every code needs an `errors.<code>` string in the locale files. Any
//! other `Err` string is treated as unexpected: the UI says what failed in its
//! own words and keeps the text for copying and the log.

use serde::Serialize;

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(tag = "code", rename_all = "camelCase")]
pub enum UserError {
    PicardNotFound,
    /// Every selected song is on a remote server.
    PicardRemoteOnly,
    NoLocalFiles,
    NothingToOpen,
    FileNotFound {
        path: String,
    },
    ServerNameMissing,
    ServerUsernameMissing,
    ServerUrlInvalid,
    ServerPasswordMissing,
    ServerApiKeyMissing,
    /// The account on that server is already saved as `name`.
    ServerDuplicate {
        name: String,
    },
    /// MusicBrainz is down or can't be reached.
    MusicBrainzUnavailable,
    /// The Online switch is off.
    Offline,
    StationNameMissing,
    StationUrlInvalid,
    SongInstrumental,
    /// No provider could be reached, so the search itself failed.
    LyricsUnreachable,
    /// The providers answered and none had lyrics.
    LyricsNotFound,
    LyricsMetadataMissing,
    /// Offline, with nothing saved for the song.
    LyricsOffline,
    /// Microsoft couldn't be reached, unlike `Offline`, which the user chose.
    OneDriveUnreachable,
    OneDriveCancelled,
    OneDriveOrgBlocked,
    /// The Microsoft account has no OneDrive.
    OneDriveMissing,
    OneDriveSessionExpired,
    OneDriveThrottled,
    /// A folder has to be read from scratch again.
    OneDriveResync,
    OneDriveSignInRequired,
    OneDrivePermissionRequired,
    /// This build may only read the library, which a newer one wrote.
    LibraryNeedsUpdate,
    BackupNewer,
    BackupUnreadable,
    /// A remote source refused the sign-in while a song was opening or playing.
    StreamSignInRejected,
    StreamNotFound,
    StreamUnreachable,
    StreamServerError,
}

/// The wire form, so `anyhow::bail!` can carry a code as readily as a command.
impl std::fmt::Display for UserError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", serde_json::json!(self))
    }
}

impl From<UserError> for String {
    fn from(error: UserError) -> Self {
        error.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn serialises_as_a_code_with_its_details() {
        assert_eq!(
            String::from(UserError::PicardNotFound),
            r#"{"code":"picardNotFound"}"#
        );
        assert_eq!(
            String::from(UserError::ServerDuplicate {
                name: "Home".into()
            }),
            r#"{"code":"serverDuplicate","name":"Home"}"#
        );
    }
}
