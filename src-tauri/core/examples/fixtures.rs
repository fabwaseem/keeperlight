// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

//! Renders stand-in photographs and wraps them in camera-like files.
//!   fixtures sample <dir>          the labelled sample shoot shipped with the app
//!   fixtures bench <dir> <count>   thousands of 24 MP files for speed tests
use keeperlight_core::fixtures::{Info, jpeg, raw};
use keeperlight_core::image::{Image, Tags, encode, resize};
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};

type V = [f32; 3];
fn add(a: V, b: V) -> V { [a[0] + b[0], a[1] + b[1], a[2] + b[2]] }
fn sub(a: V, b: V) -> V { [a[0] - b[0], a[1] - b[1], a[2] - b[2]] }
fn mul(a: V, k: f32) -> V { [a[0] * k, a[1] * k, a[2] * k] }
fn had(a: V, b: V) -> V { [a[0] * b[0], a[1] * b[1], a[2] * b[2]] }
fn dot(a: V, b: V) -> f32 { a[0] * b[0] + a[1] * b[1] + a[2] * b[2] }
fn norm(a: V) -> V { mul(a, 1.0 / dot(a, a).sqrt().max(1e-9)) }
fn cross(a: V, b: V) -> V { [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]] }

struct Rng(u32);
impl Rng {
    fn f(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        (self.0 >> 8) as f32 / 16_777_216.0
    }
    fn disc(&mut self) -> (f32, f32) {
        let (r, t) = (self.f().sqrt(), self.f() * std::f32::consts::TAU);
        (r * t.cos(), r * t.sin())
    }
}
fn hash(x: i32, y: i32) -> f32 {
    let mut n = (x.wrapping_mul(374761393) ^ y.wrapping_mul(668265263)) as u32;
    n = (n ^ (n >> 13)).wrapping_mul(1274126177);
    ((n ^ (n >> 16)) & 0xffff) as f32 / 65535.0
}
fn noise(x: f32, y: f32) -> f32 {
    let (ix, iy) = (x.floor(), y.floor());
    let s = |t: f32| t * t * (3.0 - 2.0 * t);
    let (fx, fy) = (s(x - ix), s(y - iy));
    let (i, j) = (ix as i32, iy as i32);
    let a = hash(i, j) * (1.0 - fx) + hash(i + 1, j) * fx;
    let b = hash(i, j + 1) * (1.0 - fx) + hash(i + 1, j + 1) * fx;
    a * (1.0 - fy) + b * fy
}
fn fbm(mut x: f32, mut y: f32) -> f32 {
    let (mut s, mut a) = (0.0, 0.5);
    for _ in 0..6 {
        s += a * noise(x, y);
        x = x * 2.03 + 11.7;
        y = y * 2.03 + 3.1;
        a *= 0.5;
    }
    s
}

#[derive(Clone)]
struct Ball { c: V, r: f32, col: V, gloss: f32, glow: f32, stripe: bool }
#[derive(Clone)]
struct Scene { balls: Vec<Ball>, floor: u8, eye: V, at: V, fov: f32, aperture: f32, focus: f32, light: V, light_r: f32, light_c: V, sky: (V, V), exposure: f32 }

fn hit(s: &Scene, o: V, d: V) -> Option<(f32, usize)> {
    let mut best = (1e9, usize::MAX);
    for (i, b) in s.balls.iter().enumerate() {
        let oc = sub(o, b.c);
        let k = dot(oc, d);
        let q = k * k - dot(oc, oc) + b.r * b.r;
        if q > 0.0 {
            let t = -k - q.sqrt();
            if t > 1e-3 && t < best.0 { best = (t, i) }
        }
    }
    if s.floor > 0 && d[1] < -1e-5 {
        let t = -o[1] / d[1];
        if t > 1e-3 && t < best.0 { best = (t, usize::MAX - 1) }
    }
    (best.1 != usize::MAX).then_some(best)
}

fn floor_colour(kind: u8, p: V) -> (V, f32) {
    match kind {
        // Felt
        1 => { let n = noise(p[0] * 160.0, p[2] * 160.0) * 0.25 + 0.85; (mul([0.02, 0.21, 0.15], n), 0.0) }
        // Oak planks
        2 => {
            let plank = (p[2] / 0.9).floor();
            let g = fbm(p[0] * 0.9 + plank * 17.0, p[2] * 14.0);
            let edge = ((p[2] / 0.9 - plank - 0.5).abs() * 2.0).powf(40.0);
            (mul([0.42, 0.25, 0.13], (0.55 + g * 0.9) * (1.0 - edge * 0.7)), 0.05)
        }
        // Wet dark stone
        _ => { let g = fbm(p[0] * 2.0, p[2] * 2.0); (mul([0.05, 0.055, 0.06], 0.5 + g), 0.25) }
    }
}

fn shade(s: &Scene, o: V, d: V, depth: u8, r: &mut Rng) -> V {
    let Some((t, i)) = hit(s, o, d) else {
        let k = (d[1] * 0.5 + 0.5).clamp(0.0, 1.0);
        return add(mul(s.sky.0, 1.0 - k), mul(s.sky.1, k));
    };
    let p = add(o, mul(d, t));
    let (n, col, gloss, glow) = if i == usize::MAX - 1 {
        let (c, g) = floor_colour(s.floor, p);
        ([0.0, 1.0, 0.0], c, g, 0.0)
    } else {
        let b = &s.balls[i];
        let n = mul(sub(p, b.c), 1.0 / b.r);
        let col = if b.stripe && n[1].abs() > 0.45 { [0.82, 0.79, 0.7] } else { b.col };
        (n, col, b.gloss, b.glow)
    };
    if glow > 0.0 { return mul(col, glow) }
    let jit = [r.f() - 0.5, r.f() - 0.5, r.f() - 0.5];
    let l = sub(add(s.light, mul(jit, s.light_r)), p);
    let ld = norm(l);
    let mut c = had(col, mul(add(s.sky.0, s.sky.1), 0.32 * (0.6 + 0.4 * n[1])));
    let nl = dot(n, ld);
    if nl > 0.0 && hit(s, add(p, mul(n, 2e-3)), ld).is_none_or(|h| h.0 * h.0 > dot(l, l) || (h.1 < s.balls.len() && s.balls[h.1].glow > 0.0)) {
        c = add(c, had(col, mul(s.light_c, nl * 30.0 / dot(l, l).max(1.0))));
        if gloss > 0.0 {
            let h = norm(sub(ld, d));
            c = add(c, mul(s.light_c, dot(n, h).max(0.0).powf(300.0) * gloss * 1.6));
        }
    }
    // Contact shadow from nearby balls
    for b in &s.balls {
        if i == usize::MAX - 1 && b.glow == 0.0 {
            let q = sub(b.c, p);
            let k = (b.r * b.r / dot(q, q).max(b.r * b.r)).powi(2);
            c = mul(c, 1.0 - 0.6 * k);
        }
    }
    if gloss > 0.0 && depth < 2 {
        let f = gloss * (0.04 + 0.96 * (1.0 + dot(d, n)).clamp(0.0, 1.0).powi(5)) + gloss * 0.03;
        let refl = shade(s, add(p, mul(n, 2e-3)), norm(sub(d, mul(n, 2.0 * dot(d, n)))), depth + 1, r);
        c = add(mul(c, 1.0 - f), mul(refl, f));
    }
    c
}

fn tone(c: V, e: f32, grain: f32) -> [u8; 3] {
    let f = |v: f32| {
        let v = v * e;
        let v = (v * (2.51 * v + 0.03)) / (v * (2.43 * v + 0.59) + 0.14);
        (v.clamp(0.0, 1.0).powf(1.0 / 2.2) * 255.0 + grain).clamp(0.0, 255.0) as u8
    };
    [f(c[0]), f(c[1]), f(c[2])]
}

fn render(s: &Scene, w: u32, h: u32, spp: u32) -> Image {
    let fw = norm(sub(s.at, s.eye));
    let rt = norm(cross(fw, [0.0, 1.0, 0.0]));
    let up = cross(rt, fw);
    let mut rgb = vec![0u8; (w * h * 3) as usize];
    let next = AtomicUsize::new(0);
    let rows: Vec<_> = rgb.chunks_exact_mut(w as usize * 3).map(std::sync::Mutex::new).collect();
    std::thread::scope(|sc| {
        for _ in 0..6 {
            sc.spawn(|| loop {
                let y = next.fetch_add(1, Ordering::Relaxed);
                let Some(row) = rows.get(y) else { break };
                let mut row = row.lock().unwrap();
                let mut r = Rng(y as u32 * 7919 + 1);
                for x in 0..w as usize {
                    let mut c = [0.0; 3];
                    for _ in 0..spp {
                        let px = ((x as f32 + r.f()) / w as f32 * 2.0 - 1.0) * s.fov;
                        let py = (1.0 - (y as f32 + r.f()) / h as f32 * 2.0) * s.fov * h as f32 / w as f32;
                        let dir = add(fw, add(mul(rt, px), mul(up, py)));
                        let (lx, ly) = r.disc();
                        let lens = add(mul(rt, lx * s.aperture), mul(up, ly * s.aperture));
                        let d = norm(sub(mul(dir, s.focus), lens));
                        let v = shade(s, add(s.eye, lens), d, 0, &mut r);
                        c = add(c, [v[0].min(12.0), v[1].min(12.0), v[2].min(12.0)]);
                    }
                    let g = (r.f() + r.f() - 1.0) * 5.0;
                    row[x * 3..x * 3 + 3].copy_from_slice(&tone(mul(c, 1.0 / spp as f32), s.exposure, g));
                }
            });
        }
    });
    drop(rows);
    Image { w, h, rgb }
}

fn b(c: V, r: f32, col: V, gloss: f32) -> Ball { Ball { c, r, col, gloss, glow: 0.0, stripe: false } }

/// Frame `k` of a burst: small camera drift, moving subject, drifting focus.
fn pool(k: usize) -> Scene {
    let t = k as f32;
    let cols: [V; 7] = [[0.75, 0.5, 0.02], [0.02, 0.06, 0.4], [0.6, 0.03, 0.02], [0.16, 0.03, 0.25], [0.75, 0.2, 0.02], [0.01, 0.2, 0.08], [0.02, 0.02, 0.02]];
    let mut v = vec![b([-2.6 + t * 0.42, 0.5, 2.1 - t * 0.12], 0.5, [0.85, 0.82, 0.72], 0.9)];
    let spots = [(0.6, 0.6), (1.7, 0.1), (1.5, 1.5), (2.9, -0.5), (2.8, 0.9), (0.2, -2.2), (3.6, -2.4)];
    for (i, (x, z)) in spots.iter().enumerate() {
        let push = if i == 0 && k > 4 { (t - 4.0) * 0.3 } else { 0.0 };
        let mut q = b([x + push, 0.5, *z], 0.5, cols[i], 0.9);
        q.stripe = i % 2 == 1;
        v.push(q);
    }
    Scene { balls: v, floor: 1, eye: [-3.4 + t * 0.03, 1.9, 7.2], at: [0.5, 0.4, 0.4], fov: 0.42, aperture: 0.13, focus: 7.1 + [0.0, 0.1, 0.9, 0.2, -0.1, 0.0, 1.6, 0.1][k % 8], light: [-1.5, 6.5, 1.0], light_r: 2.4, light_c: [1.5, 1.3, 1.05], sky: ([0.05, 0.04, 0.035], [0.02, 0.018, 0.02]), exposure: 1.35 }
}
fn ceramics(k: usize) -> Scene {
    let v = vec![
        b([-1.3, 0.8, 0.3], 0.8, [0.62, 0.24, 0.13], 0.25),
        b([0.35, 1.05, -0.9], 1.05, [0.74, 0.69, 0.6], 0.3),
        b([1.1, 0.45, 1.2], 0.45, [0.09, 0.24, 0.27], 0.5),
        b([-0.2, 0.3, 1.5], 0.3, [0.76, 0.48, 0.12], 0.4),
        b([2.4, 0.7, -0.4], 0.7, [0.32, 0.36, 0.29], 0.25),
    ];
    let t = k as f32;
    Scene { balls: v, floor: 2, eye: [0.6 + t * 0.05, 2.1, 7.5], at: [0.3, 0.55, 0.0], fov: 0.4, aperture: 0.17, focus: [6.2, 7.3, 8.4, 6.3, 5.2, 7.2][k % 6], light: [-6.0, 5.0, 3.5], light_r: 3.0, light_c: [2.6, 2.4, 2.1], sky: ([0.42, 0.4, 0.38], [0.3, 0.33, 0.38]), exposure: [1.0, 1.0, 1.05, 1.0, 1.0, 1.9][k % 6] }
}
fn lights(k: usize) -> Scene {
    let mut r = Rng(99);
    let mut v = vec![b([0.1, 0.7, 0.0], 0.7, [0.03, 0.03, 0.035], 1.0), b([1.5, 0.35, 0.7], 0.35, [0.4, 0.05, 0.03], 0.9)];
    for i in 0..70 {
        let warm: V = [[1.0, 0.55, 0.18], [1.0, 0.7, 0.35], [0.95, 0.3, 0.1], [0.3, 0.55, 1.0]][i % 4];
        v.push(Ball { c: [r.f() * 26.0 - 13.0, r.f() * 9.0 + 0.4, -14.0 - r.f() * 14.0], r: 0.09, col: warm, gloss: 0.0, glow: 16.0, stripe: false });
    }
    let t = k as f32;
    Scene { balls: v, floor: 3, eye: [-0.4 + t * 0.12, 1.2, 6.5], at: [0.3, 1.0, 0.0], fov: 0.42, aperture: 0.2, focus: [6.0, 5.95, 7.6, 6.0, 5.1][k % 5], light: [4.0, 4.5, 4.0], light_r: 1.5, light_c: [0.75, 0.6, 0.5], sky: ([0.015, 0.018, 0.03], [0.01, 0.012, 0.025]), exposure: 1.5 }
}
fn ridges(w: u32, h: u32, k: usize) -> Image {
    let ev = [1.0, 1.0, 0.45, 1.7, 1.0][k % 5];
    let pan = k as f32 * 0.03 + (k / 5) as f32 * 3.7;
    let mut r = Rng(5);
    let mut rgb = Vec::with_capacity((w * h * 3) as usize);
    for y in 0..h {
        for x in 0..w {
            let (u, v) = (x as f32 / w as f32 * 1.5 + pan, y as f32 / h as f32);
            let sun = [(u - pan - 1.02), (v - 0.4) * 1.0];
            let sd = (sun[0] * sun[0] + sun[1] * sun[1]).sqrt();
            let cloud = fbm(u * 2.0, v * 9.0);
            let g = (v / 0.55).clamp(0.0, 1.0);
            let mut c = add(mul([0.1, 0.17, 0.34], 1.0 - g), mul([0.95, 0.5, 0.24], g * g));
            c = add(c, mul([1.0, 0.62, 0.3], (cloud - 0.45).max(0.0) * g * 1.4));
            c = add(c, mul([1.6, 1.0, 0.5], (-sd * 9.0).exp() + if sd < 0.022 { 6.0 } else { 0.0 }));
            for l in 0..6 {
                let f = l as f32;
                let top = 0.44 + f * 0.085 - (fbm(u * (1.6 + f * 0.7) + f * 9.0, f * 3.3) - 0.5) * (0.34 - f * 0.02) - fbm(u * 60.0, f) * 0.004 * f;
                if v > top {
                    let haze = 1.0 - f / 5.5;
                    let tex = fbm(u * 40.0, v * 60.0) * 0.5 + 0.6;
                    let base = mul([0.018, 0.024, 0.026], tex);
                    let fog = mul([0.72, 0.42, 0.29], haze * haze * (0.75 + (v - top) * 2.2));
                    c = add(base, fog);
                }
            }
            rgb.extend(tone(c, ev * 0.8, (r.f() + r.f() - 1.0) * 5.0));
        }
    }
    Image { w, h, rgb }
}

fn info(scene: usize, secs: u32, sub: u32, portrait: bool) -> Info {
    let cams = [
        ("NIKON CORPORATION", "NIKON Z 8", "NIKKOR Z 70-200mm f/2.8 VR S", (1, 1250), 28, 1600, 135),
        ("Canon", "Canon EOS R5", "RF85mm F1.2 L USM", (1, 400), 14, 200, 85),
        ("SONY", "ILCE-7M4", "FE 50mm F1.2 GM", (1, 160), 12, 3200, 50),
        ("FUJIFILM", "X-T5", "XF23mmF1.4 R LM WR", (1, 500), 80, 160, 23),
    ];
    let (make, model, lens, shutter, fnum, iso, focal) = cams[scene % 4];
    let s = 9 * 3600 + scene as u32 * 1900 + secs;
    Info { make, model, lens, time: format!("2026:06:20 {:02}:{:02}:{:02}", s / 3600 % 24, s / 60 % 60, s % 60), sub: format!("{sub:02}"), shutter, fnum, iso, focal, orientation: if portrait { 6 } else { 1 } }
}

fn picture(scene: usize, k: usize, w: u32, h: u32, spp: u32) -> Image {
    match scene % 4 {
        0 => render(&pool(k), w, h, spp),
        1 => render(&ceramics(k), w, h, spp),
        2 => render(&lights(k), w, h, spp * 2),
        _ => ridges(w, h, k),
    }
}

fn jpg(i: &Image, q: u8) -> Vec<u8> { encode(i, q, Tags { xmp: None, exif: None }).unwrap() }

/// Rotates clockwise-stored pixels so the file needs orientation 6 to look right.
fn lay_down(i: Image) -> Image { keeperlight_core::image::orient(i, 8) }

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let dir = Path::new(&a[2]);
    std::fs::create_dir_all(dir).unwrap();
    if a[1] == "sample" {
        let (mut n, mut made) = (1, 0);
        for (scene, count) in [(0usize, 8usize), (1, 6), (2, 5), (3, 5)] {
            for k in 0..count {
                let tall = (scene == 1 && k >= 3) || (scene == 2 && k >= 3);
                let (w, h) = if tall { (1280, 1920) } else { (1920, 1280) };
                let mut i = picture(scene, k, w, h, 40);
                if tall { i = lay_down(i) }
                let (secs, sub) = match scene { 0 => (k as u32 / 8, k as u32 * 12 % 100), 1 => (k as u32 * 7, 0), 2 => (k as u32 * 4, 0), _ => (k as u32 * 30, 0) };
                let name = format!("SAMPLE_{:04}.jpg", 4100 + n);
                std::fs::write(dir.join(name), jpeg(&info(scene, secs, sub, tall), &jpg(&i, 84))).unwrap();
                n += 1;
                made += 1;
            }
        }
        println!("{made} sample pictures");
        return;
    }
    let count: usize = a[3].parse().unwrap();
    let mut pics = vec![];
    for scene in 0..4 {
        for k in 0..5 {
            let small = picture(scene, k, 1500, 1000, 6);
            // Enlarge to 24 MP with fresh grain so the JPEG costs what a camera's does.
            let mut big = upscale(&small, 6000, 4000);
            let mut r = Rng(k as u32 + 3);
            for p in big.rgb.as_chunks_mut::<3>().0 {
                let g = ((r.f() + r.f() - 1.0) * 11.0) as i32;
                for c in p { *c = (*c as i32 + g).clamp(0, 255) as u8 }
            }
            pics.push((jpg(&resize(&big, 1620), 80), jpg(&big, 82)));
        }
    }
    println!("large {} KB, medium {} KB", pics[0].1.len() / 1024, pics[0].0.len() / 1024);
    let next = AtomicUsize::new(0);
    std::thread::scope(|sc| {
        for _ in 0..4 {
            sc.spawn(|| loop {
                let i = next.fetch_add(1, Ordering::Relaxed);
                if i >= count { break }
                let (burst, k) = (i / 5, i % 5);
                let scene = burst % 4;
                let (m, l) = &pics[scene * 5 + k];
                let inf = info(scene, (burst * 6) as u32, (k * 15) as u32, burst % 5 == 4);
                let ext = ["nef", "cr3", "arw", "raf", "cr2", "jpg"][burst % 6];
                let data = if ext == "jpg" { jpeg(&inf, l) } else { raw(ext, &inf, m, l, (6000, 4000)) };
                std::fs::write(dir.join(format!("KL{:05}.{ext}", i + 1)), data).unwrap();
            });
        }
    });
    println!("{count} files");
}

fn upscale(i: &Image, w: u32, h: u32) -> Image {
    let mut rgb = Vec::with_capacity((w * h * 3) as usize);
    for y in 0..h {
        let fy = y as f32 * (i.h - 1) as f32 / (h - 1) as f32;
        let (y0, ty) = (fy as usize, fy.fract());
        let y1 = (y0 + 1).min(i.h as usize - 1);
        for x in 0..w {
            let fx = x as f32 * (i.w - 1) as f32 / (w - 1) as f32;
            let (x0, tx) = (fx as usize, fx.fract());
            let x1 = (x0 + 1).min(i.w as usize - 1);
            for c in 0..3 {
                let at = |xx: usize, yy: usize| i.rgb[(yy * i.w as usize + xx) * 3 + c] as f32;
                let v = (at(x0, y0) * (1.0 - tx) + at(x1, y0) * tx) * (1.0 - ty) + (at(x0, y1) * (1.0 - tx) + at(x1, y1) * tx) * ty;
                rgb.push(v as u8);
            }
        }
    }
    Image { w, h, rgb }
}
