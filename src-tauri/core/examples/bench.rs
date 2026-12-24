// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

//! bench <dir>: measures the preview pipeline the way the app uses it.
use keeperlight_core::pipeline::{FrameSrc, Pipeline, View};
use keeperlight_core::probe::{is_jpeg, is_raw};
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

fn pct(v: &mut [f64], p: f64) -> f64 {
    v.sort_by(f64::total_cmp);
    v[((v.len() - 1) as f64 * p) as usize]
}

fn main() {
    let dir = std::env::args().nth(1).unwrap();
    let t = Instant::now();
    let mut files: Vec<_> = std::fs::read_dir(Path::new(&dir)).unwrap().flatten().map(|e| e.path()).filter(|p| is_raw(p) || is_jpeg(p)).collect();
    files.sort();
    let n = files.len();
    println!("list {n} files: {:?}", t.elapsed());
    let frames: Vec<_> = files.into_iter().map(|p| Arc::new(FrameSrc::new(p, None))).collect();
    let t = Instant::now();
    std::thread::scope(|s| {
        for c in frames.chunks(n.div_ceil(8)) {
            s.spawn(move || c.iter().for_each(|f| { let _ = f.probe(); }));
        }
    });
    println!("read shooting data and find previews, all files: {:?}", t.elapsed());

    let workers = std::env::args().nth(2).and_then(|v| v.parse().ok()).unwrap_or(8);
    let p = Pipeline::new(workers, 1 << 30, None);
    let (tx, rx) = std::sync::mpsc::channel();
    let tx = std::sync::Mutex::new(tx);
    p.load(frames, Arc::new(move |_, r| { let _ = tx.lock().unwrap().send(r.is_ok()); }));

    for (label, view) in [("fit 2560", View::Fit(2560)), ("full 24 MP", View::Full)] {
        let mut v = vec![];
        for i in 0..12u32 {
            let t = Instant::now();
            p.get((i * 97 % n as u32, view)).unwrap();
            v.push(t.elapsed().as_secs_f64() * 1000.0);
        }
        println!("cold {label}: median {:.0} ms, worst {:.0} ms", pct(&mut v, 0.5), pct(&mut v, 1.0));
    }
    // Culling run: a new frame every 150 ms with look-ahead, while thumbnails are being built.
    p.analyse(0..n as u32);
    let (mut v, mut peak) = (vec![], 0);
    let start = 1000u32.min(n as u32 / 2);
    let steps = 120.min(n as u32 - start - 14);
    for i in start..start + steps {
        let ahead: Vec<_> = (1..=12).map(|k| (i + k, View::Fit(2560))).chain([(i, View::Full), (i + 1, View::Full)]).collect();
        let t = Instant::now();
        p.get((i, View::Fit(2560))).unwrap();
        v.push(t.elapsed().as_secs_f64() * 1000.0);
        p.look_ahead(&ahead);
        peak = peak.max(p.stats().bytes);
        std::thread::sleep(Duration::from_millis(150));
    }
    v.remove(0);
    println!("culling at 6-7 frames/s: median {:.2} ms, p95 {:.1} ms, worst {:.1} ms; cache peak {} MB of {} MB", pct(&mut v, 0.5), pct(&mut v, 0.95), pct(&mut v, 1.0), peak >> 20, p.stats().budget >> 20);
    let t = Instant::now();
    let before = rx.try_iter().count();
    let mut got = 0;
    while t.elapsed() < Duration::from_secs(20) && got + before < n {
        got += rx.recv_timeout(Duration::from_secs(5)).is_ok() as usize;
    }
    println!("thumbnail + hash + sharpness: {:.0} files/s", got as f64 / t.elapsed().as_secs_f64());
}
