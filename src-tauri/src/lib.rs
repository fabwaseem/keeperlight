// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

mod commands;
mod error;
mod protocol;
mod raw_helper;
#[cfg(windows)]
mod snap;
mod state;

use commands::{app, folder, transfer};
use keeperlight_core::db::Db;
use keeperlight_core::pipeline::{Lru, Pipeline, RawFallback};
use keeperlight_core::sidecars::Writer;
use parking_lot::Mutex;
use serde::Serialize;
use state::{App, Settings};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;
use tauri::{Emitter, Manager};

#[derive(Clone, Serialize)]
struct SidecarNote {
    id: Option<u32>,
    error: Option<String>,
}

fn folder_arg(args: &[String]) -> Option<PathBuf> {
    args.iter().skip(1).filter(|a| !a.starts_with('-')).map(PathBuf::from).find(|p| p.is_absolute() && p.is_dir())
}

/// If Windows ends the page's process, for example when memory runs out, load the page again
/// and return to the open folder. Marks are already saved, so nothing is lost.
#[cfg(windows)]
fn revive(app: tauri::AppHandle, w: &tauri::WebviewWindow) -> tauri::Result<()> {
    use webview2_com::Microsoft::Web::WebView2::Win32::{
        COREWEBVIEW2_PROCESS_FAILED_KIND, COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED,
    };
    use webview2_com::ProcessFailedEventHandler;
    w.with_webview(move |v| {
        let handler = ProcessFailedEventHandler::create(Box::new(move |view, args| {
            let mut kind = COREWEBVIEW2_PROCESS_FAILED_KIND::default();
            if let Some(a) = args {
                // SAFETY: WebView2 calls this on the UI thread with live arguments.
                unsafe { a.ProcessFailedKind(&mut kind)? };
            }
            if kind != COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED {
                return Ok(());
            }
            tracing::warn!("the page's process ended; loading it again");
            if let Some(s) = app.try_state::<App>() {
                *s.launch.lock() = s.session().ok().map(|x| x.root.clone());
            }
            // SAFETY: as above.
            view.map_or(Ok(()), |x| unsafe { x.Reload() })
        }));
        let mut token = 0;
        // SAFETY: called on the UI thread that owns the WebView; the handler is reference counted.
        let done = unsafe { v.controller().CoreWebView2().and_then(|c| c.add_ProcessFailed(&handler, &mut token)) };
        if let Err(e) = done {
            tracing::warn!("page recovery is off: {e}");
        }
    })
}

fn setup(app: &mut tauri::App) -> Result<(), Box<dyn std::error::Error>> {
    // A custom folder makes the app portable; it also keeps automated tests off real data.
    let custom = std::env::var_os("KEEPERLIGHT_DATA_DIR").map(PathBuf::from).filter(|p| p.is_absolute());
    let data = match &custom {
        Some(p) => p.clone(),
        None => app.path().app_data_dir()?,
    };
    let cache = custom.as_ref().map(|p| p.join("cache")).map_or_else(|| app.path().app_local_data_dir().map(|p| p.join("cache")), Ok)?;
    let db = Arc::new(Db::open(&data, &cache)?);
    let settings: Settings = db.setting("settings")?.and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default();
    let helper = raw_helper::find();
    let has_helper = helper.is_some();
    let cores = std::thread::available_parallelism().map_or(4, |n| n.get());
    let pipe = Arc::new(Pipeline::new(cores.saturating_sub(2).clamp(3, 8), (settings.cache_mb as usize) << 20, helper.map(|h| Box::new(h) as Box<dyn RawFallback>)));

    let handle = app.handle().clone();
    let writer = Writer::new(
        db.clone(),
        Arc::new(move |path, r| {
            let s = handle.state::<App>();
            let id = s.session().ok().and_then(|x| x.frames.read().iter().find(|f| f.key() == path).map(|f| f.id));
            let _ = handle.emit("sidecar", SidecarNote { id, error: r.err() });
        }),
    );
    let prune = db.clone();
    let limit = (settings.thumbs_gb as u64) << 30;
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(20));
        if let Err(e) = prune.prune(limit) {
            tracing::warn!("pruning thumbnails: {e}");
        }
    });
    app.manage(App {
        db,
        pipe,
        writer,
        session: Mutex::new(None),
        emit: Mutex::new(None),
        settings: Mutex::new(settings),
        cancel: Arc::default(),
        busy: Default::default(),
        thumbs: Arc::default(),
        faces: Mutex::new((0, Lru::new(64 << 20))),
        scan: Mutex::default(),
        shoots: Mutex::new(None),
        data,
        cache,
        helper: has_helper,
        launch: Mutex::new(folder_arg(&std::env::args().collect::<Vec<_>>())),
    });
    #[cfg(windows)]
    if let Some(w) = app.get_webview_window("main") {
        snap::attach(app.handle(), w.hwnd()?.0 as isize);
        revive(app.handle().clone(), &w)?;
    }
    Ok(())
}

/// There is no window yet when starting fails, so the reason goes into a plain system message.
fn give_up(reason: &str) -> ! {
    tracing::error!("Keeperlight could not start: {reason}");
    #[cfg(windows)]
    {
        use windows_sys::Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MB_OK, MessageBoxW};
        let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
        let text = wide(&format!("Keeperlight could not start.\n\n{reason}\n\nYour photos and marks are not affected. Restart Windows and try again, or reinstall Keeperlight."));
        // SAFETY: both strings are NUL-terminated and outlive the call.
        unsafe { MessageBoxW(std::ptr::null_mut(), text.as_ptr(), wide("Keeperlight").as_ptr(), MB_OK | MB_ICONERROR) };
    }
    std::process::exit(1)
}

pub fn run() {
    tracing_subscriber::fmt().with_max_level(tracing::Level::WARN).init();
    let built = tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, args, _| {
            if let Some(w) = app.get_webview_window("main") {
                let _ = w.unminimize();
                let _ = w.set_focus();
            }
            if let Some(p) = folder_arg(&args) {
                let _ = app.emit("open-folder", p.display().to_string());
            }
        }))
        .plugin(tauri_plugin_window_state::Builder::new().build())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .register_asynchronous_uri_scheme_protocol("kl", protocol::handle)
        .setup(|app| {
            if let Err(e) = setup(app) {
                give_up(&e.to_string());
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            app::app_info,
            app::save_settings,
            app::get_note,
            app::set_note,
            app::pick_folder,
            app::pick_text_file,
            app::export_data,
            app::open_place,
            app::cache_stats,
            app::clear_thumbnails,
            app::cancel_task,
            app::check_update,
            app::install_update,
            app::set_max_button,
            folder::open_folder,
            folder::forget_recent,
            folder::sample_folder,
            folder::set_marks,
            folder::get_fields,
            folder::set_fields,
            folder::preview_text,
            folder::count_codes,
            folder::frame_histogram,
            folder::frame_faces,
            folder::set_clocks,
            folder::scan_faces,
            folder::stop_scan,
            folder::shortlist,
            folder::look_ahead,
            folder::reveal,
            folder::frame_path,
            folder::free_space,
            transfer::volumes,
            transfer::ingest_preview,
            transfer::ingest_run,
            transfer::export_run,
            transfer::undo_move,
        ])
        .build(tauri::generate_context!());
    match built {
        Ok(app) => app.run(|h, e| {
            if let tauri::RunEvent::ExitRequested { .. } = e {
                raw_helper::close();
                // Every change is already in the catalogue; this only finishes the files.
                if let Some(s) = h.try_state::<App>() {
                    s.writer.flush(Duration::from_secs(8));
                }
            }
        }),
        Err(e) => give_up(&e.to_string()),
    }
}
