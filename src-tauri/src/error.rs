// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

use serde::Serialize;

/// What the interface receives: one plain sentence.
#[derive(Debug, thiserror::Error)]
#[error("{0}")]
pub struct AppError(pub String);

impl Serialize for AppError {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&self.0)
    }
}
impl From<keeperlight_core::Error> for AppError {
    fn from(e: keeperlight_core::Error) -> Self {
        AppError(e.to_string())
    }
}
impl From<tauri::Error> for AppError {
    fn from(e: tauri::Error) -> Self {
        AppError(format!("Something went wrong inside the app: {e}. Try again, or restart Keeperlight."))
    }
}
pub type Res<T> = Result<T, AppError>;
