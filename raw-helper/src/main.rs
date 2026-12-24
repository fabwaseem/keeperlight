// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

//! `keeperlight-raw <file>` writes `KLRW`, width, height (u32 LE) and RGB8 to stdout.
//!
//! A separate program on purpose: rawler is LGPL-2.1, so users can rebuild and swap this file,
//! and a decoder crash on an odd RAW file cannot take the main app down.
use rawler::analyze::{extract_full_pixels, extract_preview_pixels};
use rawler::decoders::RawDecodeParams;
use std::io::Write;
use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<_> = std::env::args_os().collect();
    let Some(path) = args.get(1) else {
        eprintln!("usage: keeperlight-raw <file>");
        return ExitCode::from(2);
    };
    let params = RawDecodeParams::default();
    let img = match extract_full_pixels(path, &params).or_else(|_| extract_preview_pixels(path, &params)) {
        Ok(i) => i.into_rgb8(),
        Err(e) => {
            eprintln!("{e}");
            return ExitCode::FAILURE;
        }
    };
    let mut out = std::io::stdout().lock();
    let ok = out
        .write_all(b"KLRW")
        .and_then(|_| out.write_all(&img.width().to_le_bytes()))
        .and_then(|_| out.write_all(&img.height().to_le_bytes()))
        .and_then(|_| out.write_all(img.as_raw()))
        .and_then(|_| out.flush());
    if ok.is_ok() { ExitCode::SUCCESS } else { ExitCode::FAILURE }
}
