// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

use crate::error::{AppError, Res};
use crate::state::{App, Settings};
use keeperlight_core::pipeline::CacheStats;
use serde::Serialize;
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use tauri::{AppHandle, Manager, State};
use tauri_plugin_opener::OpenerExt;

/// Fill both to switch updates on. See README, "Updates".
const UPDATE_ENDPOINT: &str = "";
const UPDATE_PUBKEY: &str = "";

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Recent {
    path: String,
    opened: i64,
    frames: i64,
    available: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Info {
    version: String,
    data_dir: String,
    cache_dir: String,
    settings: Settings,
    recents: Vec<Recent>,
    raw_helper: bool,
    updates: bool,
    can_undo_move: bool,
    launch: Option<String>,
}

#[tauri::command(async)]
pub fn app_info(app: AppHandle, s: State<App>) -> Res<Info> {
    Ok(Info {
        version: app.package_info().version.to_string(),
        data_dir: s.data.display().to_string(),
        cache_dir: s.cache.display().to_string(),
        settings: s.settings.lock().clone(),
        recents: s
            .db
            .recents()?
            .into_iter()
            .map(|(path, opened, frames)| Recent { available: PathBuf::from(&path).is_dir(), path, opened, frames })
            .collect(),
        raw_helper: s.helper,
        updates: !UPDATE_ENDPOINT.is_empty() && !UPDATE_PUBKEY.is_empty(),
        can_undo_move: s.db.setting("lastMove")?.is_some_and(|v| v.len() > 2),
        launch: s.launch.lock().take().map(|p| p.display().to_string()),
    })
}

#[tauri::command(async)]
pub fn save_settings(s: State<App>, settings: Settings) -> Res<()> {
    let mut n = settings;
    n.cache_mb = n.cache_mb.clamp(256, 16_384);
    n.thumbs_gb = n.thumbs_gb.clamp(1, 100);
    n.burst_ms = n.burst_ms.clamp(0, 60_000);
    n.similar_ms = n.similar_ms.clamp(0, 3_600_000);
    n.distance = n.distance.clamp(0, 32);
    let (budget, rule) = {
        let mut cur = s.settings.lock();
        let budget = (cur.cache_mb != n.cache_mb).then_some(n.cache_mb);
        let rule = ((cur.burst_ms, cur.similar_ms, cur.distance) != (n.burst_ms, n.similar_ms, n.distance)).then(|| n.rule());
        *cur = n;
        (budget, rule)
    };
    s.save_settings()?;
    if let Some(mb) = budget {
        s.pipe.set_budget((mb as usize) << 20);
    }
    if let (Some(r), Ok(x)) = (rule, s.session()) {
        *x.rule.lock() = r;
        let emit = s.emit.lock().clone();
        if let Some(e) = emit {
            x.regroup(&e);
        }
    }
    Ok(())
}

/// Small documents the interface keeps: metadata templates, code replacements, saved filters.
const NOTES: [&str; 3] = ["templates", "codes", "filters"];

#[tauri::command(async)]
pub fn get_note(s: State<App>, key: String) -> Res<Option<String>> {
    note_key(&key)?;
    Ok(s.db.setting(&key)?)
}
#[tauri::command(async)]
pub fn set_note(s: State<App>, key: String, value: String) -> Res<()> {
    note_key(&key)?;
    if value.len() > 4 << 20 {
        return Err(AppError("That list is larger than 4 MB. Split it into smaller ones.".into()));
    }
    Ok(s.db.set_setting(&key, &value)?)
}
fn note_key(k: &str) -> Res<()> {
    if NOTES.contains(&k) { Ok(()) } else { Err(AppError("Unknown setting.".into())) }
}

#[tauri::command]
pub async fn pick_folder(app: AppHandle, title: String) -> Res<Option<String>> {
    use tauri_plugin_dialog::DialogExt;
    let (tx, rx) = tokio::sync::oneshot::channel();
    let mut d = app.dialog().file().set_title(title);
    if let Some(w) = app.get_webview_window("main") {
        d = d.set_parent(&w);
    }
    d.pick_folder(move |p| {
        let _ = tx.send(p);
    });
    Ok(rx.await.ok().flatten().and_then(|p| p.into_path().ok()).map(|p| p.display().to_string()))
}

#[tauri::command]
pub async fn pick_text_file(app: AppHandle, title: String) -> Res<Option<String>> {
    use tauri_plugin_dialog::DialogExt;
    let (tx, rx) = tokio::sync::oneshot::channel();
    app.dialog().file().set_title(title).add_filter("Text", &["txt", "tsv", "csv"]).pick_file(move |p| {
        let _ = tx.send(p);
    });
    let Some(p) = rx.await.ok().flatten().and_then(|p| p.into_path().ok()) else { return Ok(None) };
    let mut b = vec![];
    std::fs::File::open(&p).and_then(|f| std::io::Read::read_to_end(&mut std::io::Read::take(f, (4 << 20) + 1), &mut b)).map_err(|e| keeperlight_core::Error::io("Reading", &p, e))?;
    if b.len() > 4 << 20 {
        return Err(AppError("That file is larger than 4 MB. Choose a plain text list.".into()));
    }
    // Lists from older photo desks are often Windows-1252; Latin-1 covers their letters.
    Ok(Some(String::from_utf8(b).unwrap_or_else(|e| e.into_bytes().iter().map(|&c| c as char).collect())))
}

/// Everything Keeperlight stores about the user, as readable JSON.
#[tauri::command]
pub async fn export_data(app: AppHandle) -> Res<Option<String>> {
    use tauri_plugin_dialog::DialogExt;
    let (tx, rx) = tokio::sync::oneshot::channel();
    app.dialog().file().set_title("Export all Keeperlight data").set_file_name("keeperlight-data.json").save_file(move |p| {
        let _ = tx.send(p);
    });
    let Some(p) = rx.await.ok().flatten().and_then(|p| p.into_path().ok()) else { return Ok(None) };
    let s = app.state::<App>();
    keeperlight_core::files::write_atomic(&p, all_data(&s)?.as_bytes())?;
    Ok(Some(p.display().to_string()))
}

fn all_data(s: &App) -> Res<String> {
    let marks: Vec<_> = s
        .db
        .all_marks()?
        .into_iter()
        .map(|(p, m)| serde_json::json!({ "path": p, "rating": m.rating, "pick": m.pick, "label": m.label }))
        .collect();
    let mut notes = serde_json::Map::new();
    for k in NOTES {
        let v = s.db.setting(k)?.map(|t| serde_json::from_str(&t).unwrap_or(serde_json::Value::String(t)));
        notes.insert(k.into(), v.unwrap_or_default());
    }
    let recents: Vec<_> = s.db.recents()?.into_iter().map(|r| r.0).collect();
    let v = serde_json::json!({ "app": "Keeperlight", "format": 1, "marks": marks, "settings": &*s.settings.lock(), "notes": notes, "recentFolders": recents });
    serde_json::to_string_pretty(&v).map_err(|e| AppError(e.to_string()))
}

#[tauri::command(async)]
pub fn open_place(app: AppHandle, s: State<App>, place: String) -> Res<()> {
    let o = app.opener();
    match place.as_str() {
        "data" => o.open_path(s.data.display().to_string(), None::<&str>),
        "source" => o.open_url("https://github.com/fabwaseem/keeperlight", None::<&str>),
        "website" => o.open_url("https://fabwaseem.com/", None::<&str>),
        _ => return Err(AppError("Unknown place.".into())),
    }
    .map_err(|e| AppError(format!("Windows could not open it: {e}.")))
}

#[tauri::command(async)]
pub fn cache_stats(s: State<App>) -> CacheStats {
    s.pipe.stats()
}
#[tauri::command(async)]
pub fn clear_thumbnails(s: State<App>) -> Res<()> {
    Ok(s.db.clear_thumbs()?)
}
#[tauri::command]
pub fn cancel_task(s: State<App>) {
    s.cancel.store(true, Ordering::SeqCst);
}

#[tauri::command]
pub async fn check_update(app: AppHandle) -> Res<Option<String>> {
    Ok(updater(&app)?.check().await.map_err(update_error)?.map(|u| u.version))
}
#[tauri::command]
pub async fn install_update(app: AppHandle) -> Res<()> {
    if let Some(u) = updater(&app)?.check().await.map_err(update_error)? {
        u.download_and_install(|_, _| {}, || {}).await.map_err(update_error)?;
    }
    Ok(())
}
fn update_error(e: tauri_plugin_updater::Error) -> AppError {
    AppError(format!("The update server could not be used: {e}. Check your connection and try again."))
}
fn updater(app: &AppHandle) -> Res<tauri_plugin_updater::Updater> {
    use tauri_plugin_updater::UpdaterExt;
    let url = UPDATE_ENDPOINT.parse().map_err(|_| AppError("Updates are not set up in this build.".into()))?;
    app.updater_builder().pubkey(UPDATE_PUBKEY).endpoints(vec![url]).and_then(|b| b.build()).map_err(update_error)
}

#[tauri::command]
pub fn set_max_button(window: tauri::Window, x: f64, y: f64, w: f64, h: f64) -> Res<()> {
    #[cfg(windows)]
    {
        let k = window.scale_factor()?;
        let p = |v: f64| (v.clamp(0.0, 20_000.0) * k).round() as i32;
        crate::snap::place(p(x), p(y), p(w), p(h));
    }
    #[cfg(not(windows))]
    let _ = (window, x, y, w, h);
    Ok(())
}
