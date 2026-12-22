use thiserror::Error;

/// Errors returned by `luminous-sync` operations.
///
/// Duplicate ops, out-of-order delivery, ops from newer builds, and deleting
/// non-existent items are handled by the merge rules and never produce errors.
#[derive(Debug, Error)]
pub enum SyncError {
    /// The provided passphrase could not unlock the E2EE vault.
    #[error("wrong passphrase")]
    WrongPassphrase,

    /// An E2EE operation was attempted while the vault is locked.
    #[error("sync vault is locked; passphrase required")]
    Locked,

    /// Ciphertext failed authenticated decryption (tampered or wrong key epoch).
    #[error("decryption failed")]
    DecryptionFailed,

    /// Encryption or key derivation failed.
    #[error("encryption failed: {0}")]
    EncryptionFailed(String),

    /// JSON serialization or deserialization failed.
    #[error("serialization error: {0}")]
    Serialization(#[from] serde_json::Error),

    /// Transport or network failure; queued ops remain preserved for retry.
    #[error("network error: {0}")]
    Network(String),

    /// The sync server rejected a request with a non-retryable status.
    #[error("server error ({status}): {message}")]
    Server { status: u16, message: String },

    /// Intact data that only a newer build may read. Keep it and try again
    /// after an update.
    #[error("written by a newer version of Luminous; update to read it")]
    NeedsNewerBuild,

    /// Caller supplied invalid configuration or input.
    #[error("invalid input: {0}")]
    InvalidInput(String),
}
