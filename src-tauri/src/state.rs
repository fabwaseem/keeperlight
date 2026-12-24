// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

use crate::error::{AppError, Res};
use keeperlight_core::db::Db;
use keeperlight_core::faces::{self, Found};
use keeperlight_core::pipeline::{Lru, Pipeline, View};
use keeperlight_core::session::{Emit, Session};
use keeperlight_core::sidecars::Writer;
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    pub theme: String,
    pub cache_mb: u32,
    pub thumbs_gb: u32,
    pub write_sidecars: bool,
    /// "adobe" writes Red, Yellow...; "bridge" writes Select, Second...
    pub label_set: String,
    pub auto_advance: bool,
    pub subfolders: bool,
    pub fade: bool,
    pub burst_ms: i64,
    pub similar_ms: i64,
    pub distance: u32,
    /// Interface state the web side owns: sizes, sort order, last export options.
    pub view: serde_json::Value,
}
impl Default for Settings {
    fn default() -> Self {
        Settings {
            theme: "system".into(),
            cache_mb: 1024,
            thumbs_gb: 2,
            write_sidecars: true,
            label_set: "adobe".into(),
            auto_advance: true,
            subfolders: true,
            fade: true,
            burst_ms: 1500,
            similar_ms: 60_000,
            distance: 16,
            view: serde_json::json!({}),
        }
    }
}
impl Settings {
    pub fn rule(&self) -> keeperlight_core::analysis::GroupRule {
        keeperlight_core::analysis::GroupRule { burst_ms: self.burst_ms, similar_ms: self.similar_ms, distance: self.distance }
    }
}

type ThumbReply = Box<dyn FnOnce() + Send>;

pub struct App {
    pub db: Arc<Db>,
    pub pipe: Arc<Pipeline>,
    pub writer: Writer,
    pub session: Mutex<Option<Arc<Session>>>,
    pub emit: Mutex<Option<Emit>>,
    pub settings: Mutex<Settings>,
    pub cancel: Arc<AtomicBool>,
    pub busy: AtomicBool,
    pub thumbs: Arc<Mutex<HashMap<u32, Vec<ThumbReply>>>>,
    /// Faces and their close-ups for the folder with this generation number.
    pub faces: Mutex<(u64, Lru<u32, Arc<Found>>)>,
    /// Tells a running look through all faces to stop.
    pub scan: Mutex<Arc<AtomicBool>>,
    pub shoots: Mutex<Option<(PathBuf, Arc<Vec<keeperlight_core::ingest::Shoot>>)>>,
    pub data: PathBuf,
    pub cache: PathBuf,
    pub helper: bool,
    pub launch: Mutex<Option<PathBuf>>,
}

impl App {
    pub fn session(&self) -> Res<Arc<Session>> {
        self.session.lock().clone().ok_or_else(|| AppError("Open a folder first.".into()))
    }
    pub fn faces(&self, id: u32) -> Res<Arc<Found>> {
        let generation = self.pipe.generation();
        {
            let mut c = self.faces.lock();
            if c.0 != generation {
                c.1.clear();
                c.0 = generation;
            }
            if let Some(f) = c.1.get(&id) {
                return Ok(f);
            }
        }
        let f = Arc::new(faces::find(&*self.pipe.passing(id, View::Full)?)?);
        let mut c = self.faces.lock();
        if c.0 == generation {
            c.1.put(id, f.clone(), f.bytes());
        }
        Ok(f)
    }
    /// Only one copy, move or export runs at a time.
    pub fn begin(&self) -> Res<Busy<'_>> {
        if self.busy.swap(true, Ordering::SeqCst) {
            return Err(AppError("Another copy or export is still running. Wait for it to finish or cancel it.".into()));
        }
        self.cancel.store(false, Ordering::SeqCst);
        Ok(Busy(self))
    }
    pub fn save_settings(&self) -> Res<()> {
        let s = serde_json::to_string(&*self.settings.lock()).map_err(|e| AppError(e.to_string()))?;
        Ok(self.db.set_setting("settings", &s)?)
    }
}
pub struct Busy<'a>(&'a App);
impl Drop for Busy<'_> {
    fn drop(&mut self) {
        self.0.busy.store(false, Ordering::SeqCst);
    }
}

const PAIRS: [(&str, &str); 5] = [("Red", "Select"), ("Yellow", "Second"), ("Green", "Approved"), ("Blue", "Review"), ("Purple", "To Do")];

pub fn label_out(label: &str, set: &str) -> String {
    PAIRS.iter().find(|p| set == "bridge" && p.0 == label).map_or(label, |p| p.1).to_string()
}
