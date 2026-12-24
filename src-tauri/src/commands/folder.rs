// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

use crate::error::{AppError, Res};
use crate::state::{App, label_out};
use keeperlight_core::analysis::{Histogram, histogram};
use keeperlight_core::db::Marks;
use keeperlight_core::pipeline::{Key, View};
use keeperlight_core::faces::Face;
use keeperlight_core::session::{Clocks, Event, Frame, Session};
use keeperlight_core::shortlist::Proposal;
use keeperlight_core::xmp::{self, Fields, Patch};
use keeperlight_core::{files, ingest, text};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::Arc;
use tauri::ipc::Channel;
use tauri::{AppHandle, Manager, State};

#[tauri::command(async)]
pub fn open_folder(app: AppHandle, s: State<App>, path: String, on_event: Channel<Event>) -> Res<()> {
    let root = PathBuf::from(&path);
    if !root.is_absolute() || !root.is_dir() {
        return Err(AppError(format!("{path} is not available. Connect the drive or card, or choose another folder.")));
    }
    if let Some(old) = s.session.lock().take() {
        old.close();
    }
    let waiting = std::mem::take(&mut *s.thumbs.lock());
    drop(waiting);
    let emit: keeperlight_core::session::Emit = Arc::new(move |e| {
        let _ = on_event.send(e);
    });
    *s.emit.lock() = Some(emit.clone());
    let (deep, rule) = {
        let c = s.settings.lock();
        (c.subfolders, c.rule())
    };
    let thumbs = s.thumbs.clone();
    let _ = &app;
    let x = Session::open(&root, deep, rule, s.db.clone(), s.pipe.clone(), emit, move |id| {
        let w = thumbs.lock().remove(&id);
        for f in w.into_iter().flatten() {
            f();
        }
    })?;
    // Changes that could not be written last time get another chance.
    for f in x.frames.read().iter() {
        let k = f.key();
        if s.settings.lock().write_sidecars && s.db.pending(&k)?.is_some() {
            s.writer.retry(&k);
        }
    }
    *s.session.lock() = Some(x);
    Ok(())
}

#[tauri::command(async)]
pub fn forget_recent(s: State<App>, path: String) -> Res<()> {
    Ok(s.db.forget_recent(&path)?)
}

/// Copies the bundled sample pictures to the user's data folder and returns that folder.
#[tauri::command(async)]
pub fn sample_folder(app: AppHandle, s: State<App>) -> Res<String> {
    let from = app.path().resource_dir()?.join("samples");
    let to = s.data.join("Sample shoot");
    std::fs::create_dir_all(&to).map_err(|e| keeperlight_core::Error::io("Creating", &to, e))?;
    let list = std::fs::read_dir(&from).map_err(|e| keeperlight_core::Error::io("Opening", &from, e))?;
    for e in list.flatten() {
        let t = to.join(e.file_name());
        if !t.exists() {
            std::fs::copy(e.path(), &t).map_err(|x| keeperlight_core::Error::io("Copying", &t, x))?;
        }
    }
    Ok(to.display().to_string())
}

#[derive(Deserialize)]
pub struct MarkItem {
    id: u32,
    rating: i8,
    pick: i8,
    label: String,
}

#[tauri::command(async)]
pub fn set_marks(s: State<App>, generation: u64, items: Vec<MarkItem>) -> Res<()> {
    let x = current(&s, generation)?;
    let (write, set) = {
        let c = s.settings.lock();
        (c.write_sidecars, c.label_set.clone())
    };
    let mut rows = vec![];
    {
        let mut all = x.frames.write();
        for m in items {
            if !(0..=5).contains(&m.rating) || !(-1..=1).contains(&m.pick) || m.label.len() > 64 {
                return Err(AppError("That mark is not valid.".into()));
            }
            let Some(f) = all.get_mut(m.id as usize) else { continue };
            (f.rating, f.pick, f.label) = (m.rating, m.pick, m.label);
            rows.push((f.key(), Marks { rating: f.rating, pick: f.pick, label: f.label.clone() }));
        }
    }
    s.db.set_marks(&rows)?;
    for (k, m) in &rows {
        // -1 is how Bridge and Lightroom-compatible tools store a rejected photo.
        let rating = if m.pick < 0 { -1 } else { m.rating };
        let p = Patch { rating: Some(rating), pick: Some(m.pick), label: Some(label_out(&m.label, &set)), ..Default::default() };
        s.writer.queue(k, &p, write)?;
    }
    Ok(())
}

fn current(s: &App, generation: u64) -> Res<Arc<Session>> {
    let x = s.session()?;
    if x.generation != generation {
        return Err(AppError("The folder changed meanwhile. Try again.".into()));
    }
    Ok(x)
}

#[tauri::command(async)]
pub fn get_fields(s: State<App>, id: u32) -> Res<Fields> {
    let f = s.session()?.frame(id)?;
    let mut v = xmp::load(&f.path)?.map(|x| x.fields).unwrap_or_default();
    if v.is_empty()
        && let Ok(p) = keeperlight_core::probe::probe_file(&f.path) {
            v = p.xmp.as_deref().and_then(|x| xmp::parse(x).ok()).map(|x| x.fields).unwrap_or_default();
        }
    if let Some(p) = s.db.pending(&f.key())? {
        v.extend(p.fields);
    }
    Ok(v)
}

#[derive(Deserialize)]
pub struct FieldItem {
    id: u32,
    fields: Fields,
}
#[derive(Serialize)]
pub struct FieldUndo {
    id: u32,
    fields: Fields,
}

/// Fills codes and variables in, stores the result, and returns the previous values for undo.
#[tauri::command(async)]
pub fn set_fields(s: State<App>, generation: u64, items: Vec<FieldItem>, expand: bool, append_keywords: bool, only_empty: bool) -> Res<Vec<FieldUndo>> {
    use keeperlight_core::xmp::Value;
    let x = current(&s, generation)?;
    if !s.settings.lock().write_sidecars {
        return Err(AppError("Captions live in XMP sidecars, and writing them is switched off. Turn on \"Write XMP sidecars\" in Settings first.".into()));
    }
    let codes = text::parse_codes(&s.db.setting("codes")?.unwrap_or_default());
    let mut undo = vec![];
    for (n, it) in items.into_iter().enumerate() {
        let f = x.frame(it.id)?;
        let stem = f.path.file_stem().map(|v| v.to_string_lossy().into_owned()).unwrap_or_default();
        let mut new = if expand { ingest::fill(&it.fields, &f.shot, &stem, n as u32 + 1, "", &codes)? } else { it.fields };
        let old = get_fields_of(&s, &f)?;
        if only_empty {
            new.retain(|k, _| !old.contains_key(k));
        }
        if append_keywords
            && let (Some(Value::Many(n)), Some(Value::Many(o))) = (new.get_mut("keywords"), old.get("keywords")) {
                let mut all = o.clone();
                for k in n.drain(..) {
                    if !all.iter().any(|a| a.eq_ignore_ascii_case(&k)) {
                        all.push(k);
                    }
                }
                *n = all;
            }
        let back = new.keys().map(|k| (k.clone(), old.get(k).cloned().unwrap_or(Value::One(String::new())))).collect();
        undo.push(FieldUndo { id: it.id, fields: back });
        if !new.is_empty() {
            s.writer.queue(&f.key(), &Patch { fields: new, ..Default::default() }, true)?;
        }
    }
    Ok(undo)
}
fn get_fields_of(s: &App, f: &keeperlight_core::session::Frame) -> Res<Fields> {
    let mut v = xmp::load(&f.path)?.map(|x| x.fields).unwrap_or_default();
    if let Some(p) = s.db.pending(&f.key())? {
        v.extend(p.fields);
    }
    Ok(v)
}

/// What the typed text turns into for one frame.
#[tauri::command(async)]
pub fn preview_text(s: State<App>, id: u32, value: String) -> Res<String> {
    let f = s.session()?.frame(id)?;
    let stem = f.path.file_stem().map(|v| v.to_string_lossy().into_owned()).unwrap_or_default();
    let codes = text::parse_codes(&s.db.setting("codes")?.unwrap_or_default());
    let c = text::Context { shot: &f.shot, stem: &stem, seq: 1, job: "" };
    Ok(text::expand(&text::replace_codes(&value, &codes), &c)?)
}

#[tauri::command(async)]
pub fn count_codes(value: String) -> usize {
    text::parse_codes(&value).len()
}

#[tauri::command(async)]
pub fn frame_histogram(s: State<App>, id: u32) -> Res<Histogram> {
    Ok(histogram(&*s.pipe.get((id, View::Fit(1280)))?))
}

/// Where the faces are, largest first. The close-ups come over `kl://face`.
#[tauri::command(async)]
pub fn frame_faces(s: State<App>, id: u32) -> Res<Vec<Face>> {
    Ok(s.faces(id)?.faces.clone())
}

#[derive(Clone, Serialize)]
pub struct Looked {
    done: usize,
    total: usize,
}

/// Looks for faces in all frames of the open folder, in the background. Can be stopped and continued.
#[tauri::command(async)]
pub fn scan_faces(s: State<App>, generation: u64, on_progress: Channel<Looked>) -> Res<()> {
    let x = current(&s, generation)?;
    let stop = Arc::new(std::sync::atomic::AtomicBool::new(false));
    // Only one runs: a new one ends the one before.
    std::mem::replace(&mut *s.scan.lock(), stop.clone()).store(true, std::sync::atomic::Ordering::SeqCst);
    Ok(x.scan_faces(&s.pipe, &s.db, &stop, |done, total| {
        let _ = on_progress.send(Looked { done, total });
    })?)
}
#[tauri::command]
pub fn stop_scan(s: State<App>) {
    s.scan.lock().store(true, std::sync::atomic::Ordering::SeqCst);
}

/// A balanced selection of about `want` frames. Changes nothing.
#[tauri::command(async)]
pub fn shortlist(s: State<App>, generation: u64, want: usize) -> Res<Proposal> {
    Ok(current(&s, generation)?.shortlist(want.min(100_000)))
}

/// Corrects camera clocks for the open folder. `write` also puts the corrected time into the XMP files.
#[tauri::command(async)]
pub fn set_clocks(s: State<App>, generation: u64, clocks: Clocks, write: bool) -> Res<Vec<Frame>> {
    let x = current(&s, generation)?;
    let moved = x.set_clocks(clocks, &s.db)?;
    if write && s.settings.lock().write_sidecars {
        let ids: std::collections::HashSet<u32> = moved.iter().map(|f| f.id).collect();
        let all: Vec<_> = x.frames.read().iter().filter(|f| f.clock != 0 || ids.contains(&f.id)).map(|f| (f.key(), f.shot.taken)).collect();
        for (k, t) in all {
            let taken = t.and_then(xmp::stamp);
            if taken.is_some() {
                s.writer.queue(&k, &Patch { taken, ..Default::default() }, true)?;
            }
        }
    }
    let emit = s.emit.lock().clone();
    if let Some(e) = emit {
        x.regroup(&e);
    }
    Ok(moved)
}

/// Order matters: nearest frames first.
#[tauri::command]
pub fn look_ahead(s: State<App>, fits: Vec<u32>, fulls: Vec<u32>, edge: u32) {
    let edge = edge.clamp(64, 8192);
    let k: Vec<Key> = fulls.iter().take(4).map(|i| (*i, View::Full)).chain(fits.iter().take(32).map(|i| (*i, View::Fit(edge)))).collect();
    s.pipe.look_ahead(&k);
}

#[tauri::command(async)]
pub fn reveal(app: AppHandle, s: State<App>, id: u32) -> Res<()> {
    use tauri_plugin_opener::OpenerExt;
    let f = s.session()?.frame(id)?;
    app.opener().reveal_item_in_dir(&f.path).map_err(|e| AppError(format!("Explorer could not show the file: {e}.")))
}

#[tauri::command(async)]
pub fn frame_path(s: State<App>, id: u32) -> Res<String> {
    Ok(s.session()?.frame(id)?.key())
}

#[tauri::command(async)]
pub fn free_space(path: String) -> Option<u64> {
    files::free_space(&PathBuf::from(path))
}
