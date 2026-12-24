// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

//! Runs `keeperlight-raw`, the separate LGPL decoder, for files without a usable preview.
use keeperlight_core::image::Image;
use keeperlight_core::pipeline::RawFallback;
use keeperlight_core::{Error, Result};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

pub struct Helper {
    exe: PathBuf,
    /// Sensor decoding is heavy; one at a time keeps culling smooth.
    one: parking_lot::Mutex<()>,
}

/// The running decoder. Starting one and closing the app take the same lock: an app that ended while
/// Windows was still creating the process would leave it behind, suspended, for good.
struct Run {
    closing: bool,
    child: Option<Child>,
}
static RUN: parking_lot::Mutex<Run> = parking_lot::Mutex::new(Run { closing: false, child: None });

/// Stops a running decoder and lets no new one start. Called when the app closes.
pub fn close() {
    let mut run = RUN.lock();
    run.closing = true;
    if let Some(mut c) = run.child.take() {
        let _ = c.kill();
        let _ = c.wait();
    }
}

pub fn find() -> Option<Helper> {
    let dir = std::env::current_exe().ok()?.parent()?.to_path_buf();
    let exe = dir.join(if cfg!(windows) { "keeperlight-raw.exe" } else { "keeperlight-raw" });
    exe.is_file().then(|| Helper { exe, one: parking_lot::Mutex::new(()) })
}

impl RawFallback for Helper {
    fn decode(&self, path: &Path) -> Result<Image> {
        let _turn = self.one.lock();
        let bad = |r: &str| Error::image(path, r);
        let mut c = Command::new(&self.exe);
        c.arg(path).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            c.creation_flags(CREATE_NO_WINDOW);
        }
        let out = {
            let mut run = RUN.lock();
            if run.closing {
                return Err(bad("the app is closing"));
            }
            let mut child = c.spawn().map_err(|_| bad("the RAW decoder could not be started"))?;
            let out = child.stdout.take().ok_or_else(|| bad("the RAW decoder gave no output"))?;
            run.child = Some(child);
            out
        };
        let reader = std::thread::spawn(move || {
            let mut b = vec![];
            out.take(1 << 30).read_to_end(&mut b).map(|_| b)
        });
        let end = Instant::now() + Duration::from_secs(40);
        let ok = loop {
            let mut run = RUN.lock();
            let Some(child) = run.child.as_mut() else { break false };
            match child.try_wait() {
                Ok(Some(s)) => {
                    run.child = None;
                    break s.success();
                }
                Ok(None) if Instant::now() < end => {
                    drop(run);
                    std::thread::sleep(Duration::from_millis(15));
                }
                _ => {
                    let _ = child.kill();
                    let _ = child.wait();
                    run.child = None;
                    break false;
                }
            }
        };
        let b = reader.join().ok().and_then(|r| r.ok()).filter(|b| ok && b.starts_with(b"KLRW") && b.len() > 12);
        let b = b.ok_or_else(|| bad("its RAW format is not supported yet"))?;
        let n = |o: usize| u32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]]);
        let (w, h) = (n(4), n(8));
        if b.len() - 12 != w as usize * h as usize * 3 {
            return Err(bad("the RAW decoder returned incomplete data"));
        }
        Ok(Image { w, h, rgb: b[12..].to_vec() })
    }
}
