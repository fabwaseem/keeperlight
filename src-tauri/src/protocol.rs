// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

//! `kl://` serves pixels to the web view: raw RGB with a 16-byte header, or thumbnail JPEGs.
//!   /thumb/<generation>/<id>
//!   /fit/<generation>/<id>/<edge>
//!   /face/<generation>/<id>/<number>
//!   /tile/<generation>/<id>/<column>/<row>
use crate::state::App;
use keeperlight_core::image::{Image, crop};
use keeperlight_core::pipeline::View;
use tauri::http::{Request, Response, StatusCode, header};
use tauri::{Manager, Runtime, UriSchemeContext, UriSchemeResponder};

pub const TILE: u32 = 1024;
const ORIGINS: [&str; 3] = ["http://tauri.localhost", "tauri://localhost", "http://localhost:1436"];

fn reply(r: UriSchemeResponder, origin: &str, status: StatusCode, kind: &str, body: Vec<u8>) {
    let res = Response::builder()
        .status(status)
        .header(header::CONTENT_TYPE, kind)
        .header(header::ACCESS_CONTROL_ALLOW_ORIGIN, origin)
        .header(header::CACHE_CONTROL, if status == StatusCode::OK && kind == "image/jpeg" { "max-age=86400" } else { "no-store" })
        .body(body);
    if let Ok(res) = res {
        r.respond(res);
    }
}

/// Width, height, full width, full height (u32 LE), then RGB8.
fn pack(i: &Image, full: (u32, u32)) -> Vec<u8> {
    let mut v = Vec::with_capacity(16 + i.rgb.len());
    for n in [i.w, i.h, full.0, full.1] {
        v.extend(n.to_le_bytes());
    }
    v.extend_from_slice(&i.rgb);
    v
}

pub fn handle<R: Runtime>(ctx: UriSchemeContext<'_, R>, req: Request<Vec<u8>>, r: UriSchemeResponder) {
    let origin = req.headers().get(header::ORIGIN).and_then(|o| o.to_str().ok()).and_then(|o| ORIGINS.into_iter().find(|x| *x == o)).unwrap_or(ORIGINS[0]);
    let path = req.uri().path().to_string();
    let mut parts = path.trim_matches('/').split('/');
    let kind = parts.next().unwrap_or("").to_string();
    let n: Vec<u32> = parts.map_while(|p| p.parse().ok()).collect();
    let app = ctx.app_handle().clone();
    let Some(s) = app.try_state::<App>() else {
        return reply(r, origin, StatusCode::SERVICE_UNAVAILABLE, "text/plain", vec![]);
    };
    // Requests for a folder that is no longer open get nothing, not another folder's picture.
    if n.first().map(|g| *g as u64) != Some(s.pipe.generation()) {
        return reply(r, origin, StatusCode::GONE, "text/plain", vec![]);
    }
    let raw = "application/octet-stream";
    match (kind.as_str(), &n[1..]) {
        ("thumb", &[id]) => thumb(app.clone(), id, origin, r),
        ("fit", &[id, edge]) if (64..=8192).contains(&edge) => {
            s.pipe.request((id, View::Fit(edge)), move |x| match x {
                Ok(i) => reply(r, origin, StatusCode::OK, raw, pack(&i, (0, 0))),
                Err(e) => reply(r, origin, StatusCode::UNPROCESSABLE_ENTITY, "text/plain", e.to_string().into_bytes()),
            });
        }
        ("face", &[id, n]) => {
            tauri::async_runtime::spawn_blocking(move || {
                let f = app.state::<App>().faces(id).ok().and_then(|f| f.close.get(n as usize).cloned());
                match f {
                    Some(j) => reply(r, origin, StatusCode::OK, "image/jpeg", j),
                    None => reply(r, origin, StatusCode::NOT_FOUND, "text/plain", vec![]),
                }
            });
        }
        ("tile", &[id, x, y]) if x < 128 && y < 128 => {
            s.pipe.request((id, View::Full), move |i| match i {
                Ok(i) => match crop(&i, x * TILE, y * TILE, TILE) {
                    Some(t) => reply(r, origin, StatusCode::OK, raw, pack(&t, (i.w, i.h))),
                    None => reply(r, origin, StatusCode::NOT_FOUND, "text/plain", vec![]),
                },
                Err(e) => reply(r, origin, StatusCode::UNPROCESSABLE_ENTITY, "text/plain", e.to_string().into_bytes()),
            });
        }
        _ => reply(r, origin, StatusCode::NOT_FOUND, "text/plain", vec![]),
    }
}

fn thumb<R: Runtime>(app: tauri::AppHandle<R>, id: u32, origin: &'static str, r: UriSchemeResponder) {
    tauri::async_runtime::spawn_blocking(move || {
        let s = app.state::<App>();
        let Ok(session) = s.session() else { return reply(r, origin, StatusCode::GONE, "text/plain", vec![]) };
        let state = |id| session.frames.read().get(id as usize).map(|f| (f.hash.is_some(), f.error.is_some(), f.key()));
        // Registering under the same lock `ready` uses means no wake-up can be missed.
        let mut waiting = s.thumbs.lock();
        match state(id) {
            Some((true, _, key)) => {
                drop(waiting);
                match s.db.thumb(&key) {
                    Ok(Some(j)) => reply(r, origin, StatusCode::OK, "image/jpeg", j),
                    _ => reply(r, origin, StatusCode::NOT_FOUND, "text/plain", vec![]),
                }
            }
            Some((false, _, _)) => {
                let again = app.clone();
                waiting.entry(id).or_default().push(Box::new(move || {
                    let s = again.state::<App>();
                    let key = s.session().ok().and_then(|x| x.frame(id).ok()).filter(|f| f.hash.is_some()).map(|f| f.key());
                    match key.and_then(|k| s.db.thumb(&k).ok().flatten()) {
                        Some(j) => reply(r, origin, StatusCode::OK, "image/jpeg", j),
                        None => reply(r, origin, StatusCode::NOT_FOUND, "text/plain", vec![]),
                    }
                }));
                drop(waiting);
                s.pipe.hurry(&[id]);
            }
            None => reply(r, origin, StatusCode::NOT_FOUND, "text/plain", vec![]),
        }
    });
}
