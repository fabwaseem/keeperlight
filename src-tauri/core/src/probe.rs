// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

//! Finds embedded JPEG previews and shooting data without decoding sensor data.
use crate::error::{Error, Result};
use crate::source::{FileSource, Source};
use crate::tiff::{Entry, Ifd, Tiff};
use serde::{Deserialize, Serialize};
use std::path::Path;

pub const RAW_EXT: &[&str] = &[
    "cr2", "cr3", "nef", "nrw", "arw", "sr2", "raf", "orf", "ori", "rw2", "dng", "pef", "srw", "3fr", "fff", "iiq",
    "rwl", "erf", "mos", "kdc", "dcr", "mrw", "x3f", "gpr",
];
pub const JPEG_EXT: &[&str] = &["jpg", "jpeg", "jpe"];

pub fn ext_of(path: &Path) -> String {
    path.extension().map(|e| e.to_string_lossy().to_ascii_lowercase()).unwrap_or_default()
}
pub fn is_raw(path: &Path) -> bool {
    RAW_EXT.contains(&ext_of(path).as_str())
}
pub fn is_jpeg(path: &Path) -> bool {
    JPEG_EXT.contains(&ext_of(path).as_str())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Embedded {
    pub offset: u64,
    pub len: u64,
    pub w: u32,
    pub h: u32,
}
impl Embedded {
    pub fn edge(&self) -> u32 {
        self.w.max(self.h)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Shot {
    pub make: Option<String>,
    pub model: Option<String>,
    pub serial: Option<String>,
    pub lens: Option<String>,
    /// Camera-local wall clock, milliseconds since 1970 as if it were UTC.
    pub taken: Option<i64>,
    pub shutter: Option<f64>,
    pub aperture: Option<f64>,
    pub iso: Option<u32>,
    pub focal: Option<f64>,
    pub width: u32,
    pub height: u32,
    pub orientation: u8,
    pub adobe_rgb: bool,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Probe {
    pub shot: Shot,
    /// Smallest first.
    pub previews: Vec<Embedded>,
    pub xmp: Option<String>,
}

impl Probe {
    /// Smallest preview whose long edge reaches `edge`, otherwise the largest there is.
    pub fn best_for(&self, edge: u32) -> Option<Embedded> {
        self.previews.iter().find(|p| p.edge() >= edge).or(self.previews.last()).copied()
    }
    /// Rotation still to apply to `p`. Some bodies store previews already upright.
    pub fn orientation_for(&self, p: &Embedded) -> u8 {
        let o = self.shot.orientation;
        if o >= 5 && p.h > p.w && self.shot.width > self.shot.height { 1 } else { o }
    }
}

pub fn probe_file(path: &Path) -> Result<Probe> {
    let src = FileSource::open(path).map_err(|e| Error::io("Reading", path, e))?;
    let mut p = probe(&src);
    if p.previews.is_empty() && is_raw(path) {
        p.previews = scan_for_jpegs(&src);
    }
    if p.previews.is_empty() && !is_raw(path) {
        return Err(Error::image(path, "no JPEG image data was found"));
    }
    Ok(p)
}

pub fn probe(src: &dyn Source) -> Probe {
    let head = src.read_upto(0, 32).unwrap_or_default();
    let mut p = Probe::default();
    if head.starts_with(&[0xff, 0xd8]) {
        jpeg_file(src, 0, src.len(), &mut p);
    } else if head.starts_with(b"FUJIFILMCCD-RAW") {
        if let Ok(b) = src.read(84, 8) {
            let be = |o: usize| u32::from_be_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]]) as u64;
            jpeg_file(src, be(0), be(4), &mut p);
        }
        if let Some((w, h)) = raf_size(src) {
            (p.shot.width, p.shot.height) = (w, h);
        }
    } else if head.get(4..12) == Some(b"ftypcrx ") {
        cr3(src, &mut p);
    } else if let Some(t) = Tiff::open(src, 0) {
        tiff_file(&t, &mut p);
    }
    p.previews.sort_by_key(|e| (e.edge(), e.len));
    p.previews.dedup_by_key(|e| e.offset);
    if p.shot.orientation == 0 || p.shot.orientation > 8 {
        p.shot.orientation = 1;
    }
    // Sensors carry a masked border. A preview nearly as large as the sensor shows the real picture size.
    let sensor = p.shot.width.max(p.shot.height);
    if let Some(b) = p.previews.last()
        && b.edge() as u64 * 20 >= sensor as u64 * 17 {
            (p.shot.width, p.shot.height) = (b.w, b.h);
        }
    p
}

/* ---------- JPEG ---------- */

/// (width, height) when the stream at `offset` is a baseline or progressive JPEG.
/// Lossless JPEG (SOF3) is sensor data and must not be mistaken for a preview.
fn jpeg_dims(src: &dyn Source, offset: u64, len: u64) -> Option<(u32, u32)> {
    let mut found = None;
    walk_jpeg(src, offset, len, |marker, _, body| {
        if matches!(marker, 0xc0..=0xc2) && body.len() >= 6 {
            let h = u16::from_be_bytes([body[1], body[2]]) as u32;
            let w = u16::from_be_bytes([body[3], body[4]]) as u32;
            if body[0] == 8 && w >= 64 && h >= 64 {
                found = Some((w, h));
            }
        }
        !matches!(marker, 0xc0..=0xcf if marker != 0xc4 && marker != 0xc8 && marker != 0xcc)
    });
    found
}

/// Calls `f(marker, body_offset, body)` for each header segment until it returns false.
pub fn walk_jpeg(src: &dyn Source, start: u64, len: u64, mut f: impl FnMut(u8, u64, &[u8]) -> bool) {
    let end = start.saturating_add(len).min(src.len());
    if src.read(start, 2).ok().as_deref() != Some(&[0xff, 0xd8]) {
        return;
    }
    let mut at = start + 2;
    for _ in 0..512 {
        let Ok(h) = src.read(at, 4) else { return };
        if h[0] != 0xff {
            return;
        }
        if h[1] == 0xff {
            at += 1;
            continue;
        }
        let n = u16::from_be_bytes([h[2], h[3]]) as u64;
        if h[1] == 0xda || h[1] == 0xd9 || n < 2 || at + 2 + n > end {
            return;
        }
        let Ok(body) = src.read(at + 4, n as usize - 2) else { return };
        if !f(h[1], at + 4, &body) {
            return;
        }
        at += 2 + n;
    }
}

fn jpeg_file(src: &dyn Source, start: u64, len: u64, p: &mut Probe) {
    let len = len.min(src.len().saturating_sub(start));
    let Some((w, h)) = jpeg_dims(src, start, len) else { return };
    p.previews.push(Embedded { offset: start, len, w, h });
    let mut exif = None;
    let mut mpf = None;
    walk_jpeg(src, start, len, |m, at, body| {
        match m {
            0xe1 if body.starts_with(b"Exif\0\0") && exif.is_none() => exif = Some(at + 6),
            0xe1 if body.starts_with(b"http://ns.adobe.com/xap/1.0/\0") => {
                p.xmp = Some(String::from_utf8_lossy(&body[29..]).into_owned())
            }
            0xe2 if body.starts_with(b"MPF\0") => mpf = Some(at + 4),
            _ => {}
        }
        true
    });
    if let Some(t) = exif.and_then(|at| Tiff::open(src, at)) {
        let xmp = p.xmp.take();
        tiff_file(&t, p);
        p.xmp = xmp.or(p.xmp.take());
    }
    // Multi-Picture Format: cameras store a screen-size copy after the main image.
    if let Some(t) = mpf.and_then(|at| Tiff::open(src, at))
        && let Some(b) = t.ifd(t.first_ifd).and_then(|i| i.get(0xb002).and_then(|e| t.bytes(e, 16 * 16))) {
            for e in b.as_chunks::<16>().0 {
                let (n, off) = (t.u32(&e[4..]), t.u32(&e[8..]));
                if off != 0 {
                    push(src, t.base + off as u64, n as u64, p);
                }
            }
        }
    // The container's own pixels are the truth for size, whatever EXIF claims.
    (p.shot.width, p.shot.height) = (w, h);
}

fn push(src: &dyn Source, offset: u64, len: u64, p: &mut Probe) {
    if len < 256 || offset.checked_add(len).is_none_or(|e| e > src.len()) || p.previews.len() > 24 {
        return;
    }
    if let Some((w, h)) = jpeg_dims(src, offset, len) {
        p.previews.push(Embedded { offset, len, w, h });
    }
}

/// Fujifilm keeps the size of the finished picture in its own list of sensor facts.
fn raf_size(src: &dyn Source) -> Option<(u32, u32)> {
    let at = u32::from_be_bytes(src.read(92, 4).ok()?.try_into().ok()?) as u64;
    let count = u32::from_be_bytes(src.read(at, 4).ok()?.try_into().ok()?).min(255);
    let mut pos = at + 4;
    for _ in 0..count {
        let h = src.read(pos, 4).ok()?;
        let (tag, len) = (u16::from_be_bytes([h[0], h[1]]), u16::from_be_bytes([h[2], h[3]]));
        if tag == 0x111 && len == 4 {
            let v = src.read(pos + 4, 4).ok()?;
            let n = |o: usize| u16::from_be_bytes([v[o], v[o + 1]]) as u32;
            return (n(0) > 0 && n(2) > 0).then(|| (n(2), n(0)));
        }
        pos += 4 + len as u64;
    }
    None
}

/* ---------- TIFF family ---------- */

fn tiff_file(t: &Tiff, p: &mut Probe) {
    let ifds = t.all_ifds();
    let Some(first) = ifds.first() else { return };
    basics(t, first, p);
    for ifd in &ifds {
        // Phones store sky, skin and depth masks as JPEGs too. They are not pictures.
        let mask = matches!(t.int(ifd, 0xfe), Some(4 | 8 | 16 | 0x10004)) || matches!(t.int(ifd, 0x106), Some(4 | 51177 | 52527));
        if mask {
            continue;
        }
        for (o, n) in [(0x201, 0x202), (0x111, 0x117), (0x144, 0x145)] {
            let (Some(o), Some(n)) = (ifd.get(o), ifd.get(n)) else { continue };
            let (o, n) = (t.ints(o), t.ints(n));
            if o.len() == 1 && n.len() == 1 {
                push(t.src, t.base + o[0] as u64, n[0] as u64, p);
            }
        }
        // Panasonic keeps the whole camera JPEG, with its own EXIF, in one tag.
        if let Some(e) = ifd.get(0x2e).filter(|e| e.kind == 7 && e.count > 4096) {
            let mut inner = Probe::default();
            jpeg_file(t.src, e.pos, e.count as u64, &mut inner);
            p.previews.append(&mut inner.previews);
            merge(&mut p.shot, inner.shot);
            // The sensor area without its border, then the sensitivity, are Panasonic's own tags.
            if let [Some(top), Some(left), Some(bottom), Some(right)] = [4, 5, 6, 7].map(|n| t.int(ifd, n))
                && bottom > top && right > left && right < 65536 && bottom < 65536 {
                    (p.shot.width, p.shot.height) = (right - left, bottom - top);
                }
            p.shot.iso = p.shot.iso.or_else(|| t.int(ifd, 0x17)).or_else(|| t.int(ifd, 0x37)).filter(|v| *v > 0);
        }
        // Largest non-preview picture is the sensor size.
        if let (Some(w), Some(h)) = (t.int(ifd, 0x100), t.int(ifd, 0x101))
            && w as u64 * h as u64 > p.shot.width as u64 * p.shot.height as u64 && w < 65536 && h < 65536 {
                (p.shot.width, p.shot.height) = (w, h);
            }
    }
    let exif = first.get(0x8769).and_then(|e| t.ints(e).first().copied()).and_then(|o| t.ifd(o));
    if let Some(x) = exif {
        exif_ifd(t, &x, p);
        if let Some(m) = x.get(0x927c) {
            maker_note(t, m, p);
        }
    }
    if p.shot.lens.is_none() {
        // DNG files describe an unnamed lens by its range.
        p.shot.lens = first.get(0xc630).and_then(|e| t.bytes(e, 32)).and_then(|b| lens_range(t, &b));
    }
}

fn merge(a: &mut Shot, b: Shot) {
    macro_rules! or { ($($f:ident),*) => { $( if a.$f.is_none() { a.$f = b.$f; } )* } }
    or!(make, model, serial, lens, taken, shutter, aperture, iso, focal);
    if a.orientation == 0 {
        a.orientation = b.orientation;
    }
    a.adobe_rgb |= b.adobe_rgb;
}

fn basics(t: &Tiff, i: &Ifd, p: &mut Probe) {
    let s = &mut p.shot;
    s.make = t.text(i, 0x10f);
    s.model = t.text(i, 0x110).map(|m| tidy_model(&m, s.make.as_deref()));
    s.orientation = t.int(i, 0x112).unwrap_or(0).min(255) as u8;
    s.taken = t.text(i, 0x132).and_then(|d| parse_time(&d, None));
    if p.xmp.is_none() {
        p.xmp = i.get(700).and_then(|e| t.bytes(e, 1 << 20)).map(|b| String::from_utf8_lossy(&b).into_owned());
    }
}

/// "NIKON CORPORATION" + "NIKON Z 8" reads as "Nikon Z 8".
fn tidy_model(model: &str, make: Option<&str>) -> String {
    let title = |b: &str| {
        let mut c = b.chars();
        c.next().map(|f| f.to_uppercase().collect::<String>() + &c.as_str().to_lowercase()).unwrap_or_default()
    };
    let brand = make.and_then(|m| m.split_whitespace().next()).unwrap_or("");
    // Pentax bodies name Ricoh as their maker; OM bodies carry the brand inside the model.
    let first = model.split_whitespace().next().unwrap_or("");
    if first.eq_ignore_ascii_case("pentax") {
        return format!("Pentax{}", &model[first.len()..]);
    }
    match model.get(..brand.len()) {
        Some(p) if !brand.is_empty() && p.eq_ignore_ascii_case(brand) => {
            let rest = &model[brand.len()..];
            if rest.starts_with(' ') || rest.is_empty() { format!("{}{rest}", title(brand)) } else { model.to_string() }
        }
        _ => format!("{} {model}", title(brand)).trim().to_string(),
    }
}

fn exif_ifd(t: &Tiff, x: &Ifd, p: &mut Probe) {
    // What this block leaves out may already be known from another one.
    let known = std::mem::take(&mut p.shot);
    p.shot = Shot { make: known.make.clone(), model: known.model.clone(), taken: known.taken, orientation: known.orientation, width: known.width, height: known.height, ..Shot::default() };
    let s = &mut p.shot;
    s.shutter = t.ratio(x, 0x829a).filter(|v| *v > 0.0);
    s.aperture = t.ratio(x, 0x829d).filter(|v| *v > 0.0);
    s.iso = t.int(x, 0x8827).filter(|&v| v > 0 && v != 65535).or_else(|| t.int(x, 0x8832)).or_else(|| t.int(x, 0x8831));
    s.focal = t.ratio(x, 0x920a).filter(|v| *v > 0.0);
    s.lens = t.text(x, 0xa434).filter(|l| l.chars().any(|c| c.is_alphanumeric()));
    if s.lens.is_none() {
        s.lens = x.get(0xa432).and_then(|e| t.bytes(e, 32)).and_then(|b| lens_range(t, &b));
    }
    s.serial = t.text(x, 0xa431);
    if let Some(ms) = t.text(x, 0x9003).and_then(|d| parse_time(&d, t.text(x, 0x9291).as_deref())) {
        s.taken = Some(ms);
    }
    let interop = t.int(x, 0xa005).and_then(|o| t.ifd(o)).and_then(|i| t.text(&i, 1));
    s.adobe_rgb = t.int(x, 0xa001) == Some(2)
        || (t.int(x, 0xa001) == Some(65535) && interop.as_deref().is_some_and(|v| v.starts_with("R03")));
    merge(s, known);
}

fn maker_note(t: &Tiff, m: &Entry, p: &mut Probe) {
    let Ok(h) = t.src.read_upto(m.pos, 16) else { return };
    if h.starts_with(b"Nikon\0") {
        // Type 3 notes hold a complete TIFF with a preview directory.
        if let Some(n) = Tiff::open(t.src, m.pos + 10) {
            let notes = n.ifd(n.first_ifd);
            // Older bodies store only the lens range, not its name.
            if p.shot.lens.is_none() {
                p.shot.lens = notes.as_ref().and_then(|i| i.get(0x84)).and_then(|e| n.bytes(e, 32)).and_then(|b| lens_range(&n, &b));
            }
            let pv = notes.and_then(|i| n.int(&i, 0x11)).and_then(|o| n.ifd(o));
            if let Some(pv) = pv
                && let (Some(o), Some(l)) = (n.int(&pv, 0x201), n.int(&pv, 0x202)) {
                    push(t.src, n.base + o as u64, l as u64, p);
                }
        }
    } else if h.starts_with(b"Panasonic\0") {
        // Offsets count from the start of the surrounding EXIF block.
        if let Some(i) = t.ifd((m.pos.saturating_sub(t.base) as u32).saturating_add(12))
            && p.shot.lens.is_none() {
                p.shot.lens = t.text(&i, 0x51).filter(|l| l.chars().any(|c| c.is_alphanumeric()));
            }
    } else if h.starts_with(b"OLYMPUS\0") || h.starts_with(b"OM SYSTEM\0") {
        let skip = if h.starts_with(b"OM") { 16 } else { 12 };
        let n = Tiff { src: t.src, base: m.pos, le: t.le, first_ifd: skip };
        let cs = n.ifd(skip).and_then(|i| n.int(&i, 0x2020)).and_then(|o| n.ifd(o));
        if let Some(cs) = cs
            && let (Some(o), Some(l)) = (n.int(&cs, 0x101), n.int(&cs, 0x102)) {
                push(t.src, n.base + o as u64, l as u64, p);
            }
    }
}

/// "24-70mm f/2.8" from four fractions: shortest and longest focal length, widest aperture at each.
fn lens_range(t: &Tiff, b: &[u8]) -> Option<String> {
    let v: Vec<f64> = b.as_chunks::<8>().0.iter().map(|c| t.u32(c) as f64 / t.u32(&c[4..]) as f64).collect();
    let [near, far, wide, long] = v[..] else { return None };
    if !v.iter().all(|x| x.is_finite() && *x > 0.0) {
        return None;
    }
    let pair = |a: f64, b: f64| if a == b { format!("{a}") } else { format!("{a}-{b}") };
    let round = |x: f64| (x * 10.0).round() / 10.0;
    Some(format!("{}mm f/{}", pair(round(near), round(far)), pair(round(wide), round(long))))
}

pub fn parse_time(s: &str, sub: Option<&str>) -> Option<i64> {
    let n: Vec<i64> = s.split(|c: char| !c.is_ascii_digit()).filter(|p| !p.is_empty()).map_while(|p| p.parse().ok()).collect();
    if n.len() < 6 {
        return None;
    }
    let d = chrono::NaiveDate::from_ymd_opt(n[0] as i32, n[1] as u32, n[2] as u32)?;
    let ms = d.and_hms_opt(n[3] as u32, n[4] as u32, n[5] as u32)?.and_utc().timestamp_millis();
    let frac = sub
        .map(|f| f.trim().chars().take_while(|c| c.is_ascii_digit()).take(3).collect::<String>())
        .filter(|f| !f.is_empty())
        .and_then(|f| format!("{f:0<3}").parse::<i64>().ok())
        .unwrap_or(0);
    (n[0] > 1970).then_some(ms + frac)
}

/* ---------- Canon CR3 (ISO base media) ---------- */

struct BoxAt {
    kind: [u8; 4],
    start: u64,
    end: u64,
}

fn boxes(src: &dyn Source, mut at: u64, end: u64) -> Vec<BoxAt> {
    let mut out = vec![];
    while at + 8 <= end && out.len() < 256 {
        let Ok(h) = src.read(at, 8) else { break };
        let (mut size, mut head) = (u32::from_be_bytes([h[0], h[1], h[2], h[3]]) as u64, 8);
        if size == 1 {
            let Ok(b) = src.read(at + 8, 8) else { break };
            size = u64::from_be_bytes([b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7]]);
            head = 16;
        } else if size == 0 {
            size = end - at;
        }
        let Some(stop) = at.checked_add(size).filter(|s| *s <= end && size >= head) else { break };
        out.push(BoxAt { kind: [h[4], h[5], h[6], h[7]], start: at + head, end: stop });
        at = stop;
    }
    out
}

fn cr3(src: &dyn Source, p: &mut Probe) {
    const XMP: [u8; 4] = [0xbe, 0x7a, 0xcf, 0xcb];
    const CANON: [u8; 4] = [0x85, 0xc0, 0xb6, 0x87];
    const PREVIEW: [u8; 4] = [0xea, 0xf4, 0x2b, 0x5e];
    let id = |b: &BoxAt| src.read(b.start, 4).ok();
    for b in boxes(src, 0, src.len()) {
        match &b.kind {
            b"moov" => {
                for m in boxes(src, b.start, b.end) {
                    if &m.kind == b"uuid" && id(&m).as_deref() == Some(&CANON) {
                        canon_boxes(src, &m, p);
                    } else if &m.kind == b"trak" {
                        cr3_track(src, &m, p);
                    }
                }
            }
            b"uuid" if id(&b).as_deref() == Some(&XMP) => {
                if b.end - b.start < 1 << 20 {
                    p.xmp = src.read(b.start + 16, (b.end - b.start - 16) as usize).ok().map(|x| String::from_utf8_lossy(&x).into_owned());
                }
            }
            b"uuid" if id(&b).as_deref() == Some(&PREVIEW) => find_soi(src, b.start, b.end, p),
            _ => {}
        }
    }
}

fn canon_boxes(src: &dyn Source, m: &BoxAt, p: &mut Probe) {
    for c in boxes(src, m.start + 16, m.end) {
        match &c.kind {
            b"CMT1" | b"CMT2" => {
                if let Some((t, i)) = Tiff::open(src, c.start).and_then(|t| t.ifd(t.first_ifd).map(|i| (t, i))) {
                    if &c.kind == b"CMT1" {
                        let (w, h) = (p.shot.width, p.shot.height);
                        basics(&t, &i, p);
                        (p.shot.width, p.shot.height) = (t.int(&i, 0x100).unwrap_or(w), t.int(&i, 0x101).unwrap_or(h));
                    } else {
                        exif_ifd(&t, &i, p);
                    }
                }
            }
            b"THMB" => find_soi(src, c.start, c.end, p),
            _ => {}
        }
    }
}

/// The JPEG begins a few bytes into Canon's preview boxes, after a small header.
fn find_soi(src: &dyn Source, start: u64, end: u64, p: &mut Probe) {
    let Ok(h) = src.read_upto(start, 128) else { return };
    if let Some(i) = h.windows(3).position(|w| w == [0xff, 0xd8, 0xff]) {
        let at = start + i as u64;
        push(src, at, end.saturating_sub(at), p);
    }
}

fn cr3_track(src: &dyn Source, trak: &BoxAt, p: &mut Probe) {
    let child = |b: &BoxAt, k: &[u8; 4]| boxes(src, b.start, b.end).into_iter().find(|c| &c.kind == k);
    let Some(stbl) = child(trak, b"mdia").and_then(|b| child(&b, b"minf")).and_then(|b| child(&b, b"stbl")) else { return };
    let be32 = |at: u64| src.read(at, 4).ok().map(|b| u32::from_be_bytes([b[0], b[1], b[2], b[3]]) as u64);
    let size = child(&stbl, b"stsz").and_then(|b| match be32(b.start + 4)? {
        0 => be32(b.start + 12),
        n => Some(n),
    });
    let off = child(&stbl, b"co64")
        .and_then(|b| Some((be32(b.start + 8)? << 32) | be32(b.start + 12)?))
        .or_else(|| child(&stbl, b"stco").and_then(|b| be32(b.start + 8)));
    if let (Some(o), Some(n)) = (off, size) {
        push(src, o, n, p);
    }
}

/* ---------- Last resort ---------- */

/// Unknown layout: look for JPEG streams near the front of the file.
fn scan_for_jpegs(src: &dyn Source) -> Vec<Embedded> {
    let mut p = Probe::default();
    let Ok(buf) = src.read_upto(0, 24 << 20) else { return vec![] };
    let mut i = 0;
    while let Some(k) = buf[i..].windows(3).position(|w| w == [0xff, 0xd8, 0xff]) {
        let at = (i + k) as u64;
        if let Some((w, h)) = jpeg_dims(src, at, src.len() - at) {
            p.previews.push(Embedded { offset: at, len: (src.len() - at).min(40 << 20), w, h });
        }
        i += k + 3;
        if p.previews.len() > 6 {
            break;
        }
    }
    p.previews.sort_by_key(|e| e.edge());
    p.previews
}

#[cfg(test)]
mod names {
    use super::tidy_model;

    #[test]
    fn camera_names_read_well() {
        for (make, model, want) in [
            ("NIKON CORPORATION", "NIKON Z 8", "Nikon Z 8"),
            ("Canon", "Canon EOS R5", "Canon EOS R5"),
            ("SONY", "ILCE-7M4", "Sony ILCE-7M4"),
            ("OM Digital Solutions", "OM-1MarkII", "OM-1MarkII"),
            ("RICOH IMAGING COMPANY, LTD.", "PENTAX K-1", "Pentax K-1"),
            ("FUJIFILM", "X-T4", "Fujifilm X-T4"),
            ("", "Thing", "Thing"),
        ] {
            assert_eq!(tidy_model(model, Some(make)), want);
        }
    }
}
