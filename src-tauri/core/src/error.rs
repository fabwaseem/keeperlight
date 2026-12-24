// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

use std::path::Path;

/// Every variant renders as a plain sentence the interface can show unchanged.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("{what} {} failed: {source}. {hint}", path)]
    Io { what: &'static str, path: String, source: std::io::Error, hint: &'static str },
    #[error("{name} could not be read as an image: {reason}. The file itself was not changed.")]
    Image { name: String, reason: String },
    #[error("The sidecar {name} is not valid XML, so it was left untouched. Fix or rename it, then try again. ({reason})")]
    Xmp { name: String, reason: String },
    #[error("Keeperlight's catalogue could not be updated: {0}. Restart the app; if it happens again, check free disk space.")]
    Db(#[from] rusqlite::Error),
    #[error("{0}")]
    Invalid(String),
    #[error("Cancelled.")]
    Cancelled,
}

pub type Result<T> = std::result::Result<T, Error>;

impl Error {
    pub fn io(what: &'static str, path: &Path, source: std::io::Error) -> Self {
        use std::io::ErrorKind as K;
        let hint = match source.kind() {
            K::NotFound => "Check that the drive or card is still connected.",
            K::PermissionDenied => "The folder may be write-protected or the file open in another app.",
            K::StorageFull => "Free some space or choose another folder.",
            _ => "Check the drive and try again.",
        };
        Error::Io { what, path: path.display().to_string(), source, hint }
    }
    pub fn image(path: &Path, reason: impl ToString) -> Self {
        Error::Image { name: name_of(path), reason: reason.to_string() }
    }
    pub fn invalid(msg: impl Into<String>) -> Self {
        Error::Invalid(msg.into())
    }
}

pub fn name_of(path: &Path) -> String {
    path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| path.display().to_string())
}
