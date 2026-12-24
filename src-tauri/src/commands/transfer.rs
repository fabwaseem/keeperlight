// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

use crate::error::{AppError, Res};
use crate::state::App;
use keeperlight_core::pipeline::View;
use keeperlight_core::{export, ingest, text};
use serde::Serialize;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;
use tauri::State;
use tauri::ipc::Channel;

#[tauri::command(async)]
pub fn volumes() -> Vec<ingest::Volume> {
    ingest::volumes()
}

fn shoots(s: &App, source: &std::path::Path, fresh: bool) -> Res<Arc<Vec<ingest::Shoot>>> {
    if !fresh
        && let Some((p, v)) = &*s.shoots.lock()
            && p == source {
                return Ok(v.clone());
            }
    let v = Arc::new(ingest::gather(source, &std::sync::atomic::AtomicBool::new(false))?);
    *s.shoots.lock() = Some((source.to_path_buf(), v.clone()));
    Ok(v)
}

#[tauri::command(async)]
pub fn ingest_preview(s: State<App>, options: ingest::Options, fresh: bool) -> Res<ingest::Preview> {
    let v = shoots(&s, &options.source, fresh)?;
    Ok(ingest::preview(&options, &v, &s.db))
}

#[tauri::command(async)]
pub fn ingest_run(s: State<App>, options: ingest::Options, on_progress: Channel<ingest::Progress>) -> Res<ingest::Report> {
    let _busy = s.begin()?;
    let v = shoots(&s, &options.source, true)?;
    let codes = text::parse_codes(&s.db.setting("codes")?.unwrap_or_default());
    let r = ingest::run(&options, &v, &s.db, &codes, &s.cancel, |p| {
        let _ = on_progress.send(p);
    });
    Ok(r?)
}

#[derive(Clone, Serialize)]
pub struct Step {
    done: usize,
    total: usize,
    name: String,
}

#[tauri::command(async)]
pub fn export_run(s: State<App>, options: export::Options, on_progress: Channel<Step>) -> Res<export::Report> {
    let _busy = s.begin()?;
    let x = s.session()?;
    if !s.writer.flush(Duration::from_secs(60)) {
        return Err(AppError("Some sidecars are still being written. Wait a moment and try again.".into()));
    }
    let frames = options.ids.iter().map(|i| x.frame(*i)).collect::<Result<Vec<_>, _>>()?;
    let total = frames.len();
    let r = export::run(&options, &frames, &|id| s.pipe.get((id, View::Full)), &s.cancel, |done, name| {
        let _ = on_progress.send(Step { done, total, name: name.to_string() });
    })?;
    if !r.moved.is_empty() {
        let names: Vec<(String, String)> = r.moved.iter().map(|(a, b)| (a.display().to_string(), b.display().to_string())).collect();
        s.db.moved(&names)?;
        s.db.set_setting("lastMove", &serde_json::to_string(&names).unwrap_or_default())?;
    }
    Ok(r)
}

#[derive(Serialize)]
pub struct Undone {
    restored: usize,
    problems: Vec<String>,
}

#[tauri::command(async)]
pub fn undo_move(s: State<App>) -> Res<Undone> {
    let _busy = s.begin()?;
    let v: Vec<(PathBuf, PathBuf)> = s.db.setting("lastMove")?.and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
    if v.is_empty() {
        return Err(AppError("There is no move to undo.".into()));
    }
    let (ok, problems) = export::undo_move(&v);
    let back: Vec<_> = ok.iter().map(|(a, b)| (a.display().to_string(), b.display().to_string())).collect();
    s.db.moved(&back)?;
    let left: Vec<_> = v.into_iter().filter(|(a, _)| !ok.iter().any(|(_, x)| x == a)).collect();
    s.db.set_setting("lastMove", &serde_json::to_string(&left).unwrap_or_default())?;
    Ok(Undone { restored: ok.len(), problems })
}
