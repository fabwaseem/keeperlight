// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

//! Keeperlight's engine. Knows nothing about Tauri.
pub mod analysis;
pub mod db;
pub mod error;
pub mod export;
pub mod faces;
pub mod files;
pub mod fixtures;
pub mod image;
pub mod ingest;
pub mod pipeline;
pub mod probe;
pub mod session;
pub mod shortlist;
pub mod sidecars;
pub mod source;
pub mod text;
pub mod tiff;
pub mod tiffwrite;
pub mod xmp;
pub use error::{Error, Result, name_of};
