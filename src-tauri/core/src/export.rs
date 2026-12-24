// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

//! Copying, moving and exporting chosen frames.
use crate::error::{Error, Result, name_of};
use crate::files::{copy_verified, free_stem, move_file, write_atomic};
use crate::image::{Image, Tags, encode, resize};
use crate::session::{Frame, exts, family};
use crate::text::{Context, expand, safe_name};
use crate::tiffwrite::{Val, tiff};
use crate::xmp::{self, Patch};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Mode {
    Copy,
    Move,
    Jpeg,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Options {
    pub ids: Vec<u32>,
    pub mode: Mode,
    pub dest: PathBuf,
    pub name: String,
    pub job: String,
    pub start: u32,
    /// Long edge in pixels; 0 keeps the full size.
    pub edge: u32,
    pub quality: u8,
    pub metadata: bool,
}

#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Report {
    pub done: usize,
    pub failed: Vec<(String, String)>,
    pub cancelled: bool,
    #[serde(skip)]
    pub moved: Vec<(PathBuf, PathBuf)>,
}

pub fn run(o: &Options, frames: &[Frame], pixels: &(dyn Fn(u32) -> Result<std::sync::Arc<Image>> + Sync), cancel: &AtomicBool, mut tell: impl FnMut(usize, &str)) -> Result<Report> {
    if !o.dest.is_dir() {
        return Err(Error::invalid(format!("{} is not available. Choose another folder.", o.dest.display())));
    }
    let mut r = Report::default();
    for (i, f) in frames.iter().enumerate() {
        if cancel.load(Ordering::Relaxed) {
            r.cancelled = true;
            break;
        }
        tell(i, &f.name);
        let res = match o.mode {
            Mode::Jpeg => jpeg(o, f, o.start + i as u32, pixels),
            _ => transfer(o, f, o.start + i as u32, cancel, &mut r.moved),
        };
        match res {
            Ok(()) => r.done += 1,
            Err(Error::Cancelled) => {
                r.cancelled = true;
                break;
            }
            Err(e) => r.failed.push((f.name.clone(), e.to_string())),
        }
    }
    tell(frames.len(), "");
    Ok(r)
}

fn stem(o: &Options, f: &Frame, seq: u32) -> Result<String> {
    let s = f.path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    Ok(safe_name(&expand(&o.name, &Context { shot: &f.shot, stem: &s, seq, job: o.job.trim() })?))
}

fn transfer(o: &Options, f: &Frame, seq: u32, cancel: &AtomicBool, moved: &mut Vec<(PathBuf, PathBuf)>) -> Result<()> {
    let files = family(f);
    let exts = exts(&files);
    if o.mode == Mode::Move && f.path.parent() == Some(o.dest.as_path()) && stem(o, f, seq)? == f.path.file_stem().unwrap_or_default().to_string_lossy() {
        return Err(Error::invalid("It is already in that folder."));
    }
    let name = free_stem(&[&o.dest], &stem(o, f, seq)?, &exts);
    let mut here: Vec<(PathBuf, PathBuf)> = vec![];
    for (p, e) in files.iter().zip(&exts) {
        let t = o.dest.join(format!("{name}.{e}"));
        let r = match o.mode {
            Mode::Move => move_file(p, &t, cancel),
            _ => copy_verified(p, std::slice::from_ref(&t), cancel, |_| {}).map(|_| ()),
        };
        if let Err(e) = r {
            // Keep a RAW and its sidecar together: put back what already went.
            if o.mode == Mode::Move {
                for (a, b) in here.iter().rev() {
                    let _ = move_file(b, a, &AtomicBool::new(false));
                }
            }
            return Err(e);
        }
        here.push((p.clone(), t));
    }
    if o.mode == Mode::Move {
        moved.extend(here);
    }
    Ok(())
}

fn jpeg(o: &Options, f: &Frame, seq: u32, pixels: &(dyn Fn(u32) -> Result<std::sync::Arc<Image>> + Sync)) -> Result<()> {
    let full = pixels(f.id)?;
    let img = if o.edge > 0 { resize(&full, o.edge) } else { (*full).clone() };
    let (mut x, mut exif) = (None, None);
    if o.metadata {
        let fields = xmp::load(&f.path)?.map(|s| s.fields).unwrap_or_default();
        let p = Patch { rating: Some(f.rating.max(0)), label: Some(f.label.clone()), fields, ..Default::default() };
        x = Some(xmp::create("", &p).map_err(Error::invalid)?);
        exif = Some(exif_of(f));
    }
    let data = encode(&img, o.quality.clamp(40, 100), Tags { xmp: x.as_deref(), exif }).map_err(|e| Error::image(&f.path, e))?;
    let name = free_stem(&[&o.dest], &stem(o, f, seq)?, &["jpg".into()]);
    write_atomic(&o.dest.join(format!("{name}.jpg")), &data)
}

fn exif_of(f: &Frame) -> Vec<u8> {
    let s = &f.shot;
    let mut main = vec![(0x112, Val::Short(vec![1]))];
    let mut x = vec![(0xa001, Val::Short(vec![1]))];
    if let Some(m) = &s.model {
        main.push((0x110, Val::Text(m.clone())));
    }
    if let Some(m) = &s.make {
        main.push((0x10f, Val::Text(m.clone())));
    }
    if let Some(t) = s.taken.and_then(chrono::DateTime::from_timestamp_millis) {
        let d = t.format("%Y:%m:%d %H:%M:%S").to_string();
        main.push((0x132, Val::Text(d.clone())));
        x.push((0x9003, Val::Text(d)));
        x.push((0x9291, Val::Text(format!("{:03}", t.timestamp_subsec_millis()))));
    }
    if let Some(v) = s.shutter {
        x.push((0x829a, if v < 1.0 { Val::Ratio(1000, (1000.0 / v).round() as u32) } else { Val::Ratio((v * 10.0).round() as u32, 10) }));
    }
    if let Some(v) = s.aperture {
        x.push((0x829d, Val::Ratio((v * 10.0).round() as u32, 10)));
    }
    if let Some(v) = s.iso {
        x.push((0x8827, Val::Short(vec![v.min(65535) as u16])));
    }
    if let Some(v) = s.focal {
        x.push((0x920a, Val::Ratio((v * 10.0).round() as u32, 10)));
    }
    if let Some(l) = &s.lens {
        x.push((0xa434, Val::Text(l.clone())));
    }
    main.push((0x8769, Val::Dir(x)));
    tiff(vec![main], 42)
}

/// Puts moved files back. Pairs that cannot return are reported, never forced.
pub fn undo_move(pairs: &[(PathBuf, PathBuf)]) -> (Vec<(PathBuf, PathBuf)>, Vec<String>) {
    let go = AtomicBool::new(false);
    let (mut ok, mut bad) = (vec![], vec![]);
    for (a, b) in pairs.iter().rev() {
        match move_file(b, a, &go) {
            Ok(()) => ok.push((b.clone(), a.clone())),
            Err(e) => bad.push(format!("{}: {e}", name_of(b))),
        }
    }
    (ok, bad)
}

pub fn is_inside(child: &Path, parent: &Path) -> bool {
    match (std::fs::canonicalize(child), std::fs::canonicalize(parent)) {
        (Ok(c), Ok(p)) => c.starts_with(p),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::probe::{Shot, probe_file};
    use crate::xmp::Value;
    use std::sync::Arc;

    fn frame(d: &Path, n: &str) -> Frame {
        let path = d.join(n);
        std::fs::write(&path, format!("raw {n}")).unwrap();
        Frame { id: 0, name: n.into(), folder: String::new(), size: 5, raw: true, companion: None, shot: Shot { taken: Some(1_781_964_191_250), model: Some("Nikon Z 8".into()), shutter: Some(1.0 / 1250.0), aperture: Some(2.8), iso: Some(640), orientation: 6, ..Default::default() }, rating: 4, pick: 1, label: "Red".into(), sharp: None, error: None, preview_edge: 0, path, mtime: 0, hash: None, clock: 0 }
    }
    fn opts(d: &Path, mode: Mode) -> Options {
        std::fs::create_dir_all(d.join("out")).unwrap();
        Options { ids: vec![], mode, dest: d.join("out"), name: "{name}".into(), job: String::new(), start: 1, edge: 300, quality: 85, metadata: true }
    }
    static GO: AtomicBool = AtomicBool::new(false);
    fn px(_: u32) -> Result<Arc<Image>> {
        Ok(Arc::new(Image { w: 600, h: 900, rgb: vec![120; 600 * 900 * 3] }))
    }

    #[test]
    fn moves_with_sidecar_and_can_undo() {
        let t = tempfile::tempdir().unwrap();
        let d = t.path();
        let f = frame(d, "a.nef");
        std::fs::write(d.join("a.xmp"), "side").unwrap();
        let mut o = opts(d, Mode::Move);
        std::fs::write(d.join("out/a.nef"), "someone else's").unwrap();
        let r = run(&o, std::slice::from_ref(&f), &px, &GO, |_, _| {}).unwrap();
        assert_eq!((r.done, r.moved.len()), (1, 2));
        assert_eq!(std::fs::read_to_string(d.join("out/a-1.nef")).unwrap(), "raw a.nef");
        assert_eq!(std::fs::read_to_string(d.join("out/a-1.xmp")).unwrap(), "side");
        assert!(!f.path.exists());
        assert!(undo_move(&r.moved).1.is_empty());
        assert_eq!(std::fs::read_to_string(&f.path).unwrap(), "raw a.nef");
        assert_eq!(std::fs::read_to_string(d.join("out/a.nef")).unwrap(), "someone else's");
        o.dest = d.to_path_buf();
        assert_eq!(run(&o, &[f], &px, &GO, |_, _| {}).unwrap().failed.len(), 1);
    }

    #[test]
    fn jpeg_carries_size_and_metadata() {
        let t = tempfile::tempdir().unwrap();
        let d = t.path();
        let f = frame(d, "a.nef");
        let mut p = Patch::default();
        p.fields.insert("caption".into(), Value::One("Cake & kisses".into()));
        xmp::save(&f.path, &p).unwrap();
        let r = run(&opts(d, Mode::Jpeg), &[f], &px, &GO, |_, _| {}).unwrap();
        assert_eq!((r.done, r.failed.len()), (1, 0));
        let q = probe_file(&d.join("out/a.jpg")).unwrap();
        assert_eq!((q.shot.width, q.shot.height, q.shot.orientation), (200, 300, 1));
        assert_eq!((q.shot.iso, q.shot.taken), (Some(640), Some(1_781_964_191_250)));
        assert!((q.shot.shutter.unwrap() - 1.0 / 1250.0).abs() < 1e-6);
        let x = xmp::parse(&q.xmp.unwrap()).unwrap();
        assert_eq!((x.rating, x.label.as_deref()), (Some(4), Some("Red")));
        assert_eq!(x.fields["caption"], Value::One("Cake & kisses".into()));
    }
}
