// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

//! Checks real camera files with the app's own reader: verify <folder> <folder for JPEG results>
use keeperlight_core::image::{Tags, encode};
use keeperlight_core::pipeline::{Pipeline, RawFallback, View, FrameSrc};
use keeperlight_core::probe::{is_jpeg, is_raw, probe_file};
use std::path::Path;
use std::sync::Arc;
use std::time::Instant;

/// Reports when a file would need the separate RAW decoder instead of pretending it worked.
struct Never;
impl RawFallback for Never {
    fn decode(&self, _: &Path) -> keeperlight_core::Result<keeperlight_core::image::Image> {
        Err(keeperlight_core::Error::Invalid("needs keeperlight-raw".into()))
    }
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let out = Path::new(&a[2]);
    std::fs::create_dir_all(out).unwrap();
    let mut files: Vec<_> = std::fs::read_dir(&a[1]).unwrap().flatten().map(|e| e.path()).filter(|p| is_raw(p) || is_jpeg(p)).collect();
    files.sort();
    for f in files {
        let name = f.file_name().unwrap().to_string_lossy().to_string();
        let t = Instant::now();
        let p = match probe_file(&f) {
            Ok(p) => p,
            Err(e) => { println!("{name}: FAILED {e}"); continue }
        };
        let read = t.elapsed();
        let s = &p.shot;
        let pv: Vec<_> = p.previews.iter().map(|b| format!("{}x{}", b.w, b.h)).collect();
        println!("{name}\n   {} {} | {} | {:?}s f/{:?} ISO {:?} {:?}mm | t={:?} | sensor {}x{} o{}{}\n   previews {}", s.make.as_deref().unwrap_or("?"), s.model.as_deref().unwrap_or("?"), s.lens.as_deref().unwrap_or("NO LENS"), s.shutter, s.aperture, s.iso, s.focal, s.taken, s.width, s.height, s.orientation, if s.adobe_rgb { " AdobeRGB" } else { "" }, pv.join(" "));
        let pipe = Pipeline::new(2, 1 << 30, Some(Box::new(Never)));
        pipe.load(vec![Arc::new(FrameSrc::new(f.clone(), None))], Arc::new(|_, _| {}));
        for (what, v) in [("fit", View::Fit(2560)), ("full", View::Full)] {
            let t = Instant::now();
            match pipe.get((0, v)) {
                Ok(i) => {
                    println!("   {what} {}x{} in {} ms (read {} ms)", i.w, i.h, t.elapsed().as_millis(), read.as_millis());
                    if what == "fit" { std::fs::write(out.join(format!("{name}.jpg")), encode(&i, 85, Tags { xmp: None, exif: None }).unwrap()).unwrap() }
                }
                Err(e) => println!("   {what} FAILED {e}"),
            }
        }
    }
}
