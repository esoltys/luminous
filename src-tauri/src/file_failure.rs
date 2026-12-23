//! One file an operation on the library couldn't handle, and why. The frontend
//! translates `reason` (`fileFailure.*`); `message` is the raw error.

use std::io;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum FileFailureReason {
    FileMissing,
    DiskFull,
    AccessDenied,
    FolderNotCreated,
    /// The file was moved, but the library still has its old location.
    LibraryNotUpdated,
    /// Remote songs and CUE sheet tracks have no file of their own to write.
    NotEditable,
    Other,
}

impl FileFailureReason {
    /// What a filesystem error says went wrong, or `fallback` if it doesn't.
    pub fn of_io(error: &io::Error, fallback: Self) -> Self {
        match error.kind() {
            io::ErrorKind::NotFound => Self::FileMissing,
            io::ErrorKind::StorageFull => Self::DiskFull,
            io::ErrorKind::PermissionDenied | io::ErrorKind::ReadOnlyFilesystem => {
                Self::AccessDenied
            }
            _ => fallback,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileFailure {
    pub path: String,
    pub reason: FileFailureReason,
    pub message: String,
}

impl FileFailure {
    pub fn new(path: impl Into<String>, reason: FileFailureReason, message: impl ToString) -> Self {
        Self {
            path: path.into(),
            reason,
            message: message.to_string(),
        }
    }

    /// A failed filesystem operation on `path`. `fallback` is the reason when
    /// the error itself names none.
    pub fn of_io(path: impl Into<String>, fallback: FileFailureReason, error: &io::Error) -> Self {
        Self::new(path, FileFailureReason::of_io(error, fallback), error)
    }
}
