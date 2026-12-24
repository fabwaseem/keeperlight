// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

//! Card to disk: plan, copy to one or two places, verify, rename, caption.
use crate::db::Db;
use crate::error::{Error, Result, name_of};
use crate::files::{copy_verified, free_space, free_stem, hash_file};
use crate::probe::{Shot, ext_of, is_jpeg, is_raw, probe_file};
use crate::text::{Codes, Context, expand, replace_codes, safe_folder, safe_name};
use crate::xmp::{self, Fields, Patch, Value};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Options {
    pub source: PathBuf,
    pub dest: PathBuf,
    pub second: Option<PathBuf>,
    pub folder: String,
    pub name: String,
    pub job: String,
    pub start: u32,
    pub skip_known: bool,
    #[serde(default)]
    pub fields: Fields,
}

/// One shot: RAW, JPEG and sidecar share a new name.
pub struct Shoot {
    pub files: Vec<PathBuf>,
    pub shot: Shot,
    pub bytes: u64,
}

#[derive(Debug, Default, Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct Preview {
    pub shots: usize,
    pub files: usize,
    pub bytes: u64,
    pub known: usize,
    pub first: Option<String>,
    pub last: Option<String>,
    pub examples: Vec<(String, String)>,
    /// Folder that opens after the copy.
    pub open: String,
    pub problems: Vec<String>,
}

#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Report {
    pub copied: usize,
    pub files: usize,
    pub bytes: u64,
    pub already_there: usize,
    pub failed: Vec<(String, String)>,
    pub cancelled: bool,
    pub open: String,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Progress {
    pub done: usize,
    pub total: usize,
    pub bytes: u64,
    pub total_bytes: u64,
    pub name: String,
}

pub fn gather(source: &Path, cancel: &AtomicBool) -> Result<Vec<Shoot>> {
    std::fs::read_dir(source).map_err(|e| Error::io("Opening", source, e))?;
    let mut map: HashMap<PathBuf, Vec<PathBuf>> = HashMap::new();
    for e in walkdir::WalkDir::new(source).max_depth(12).into_iter().flatten() {
        let p = e.path();
        if e.file_type().is_file() && (is_raw(p) || is_jpeg(p) || ext_of(p) == "xmp") && !name_of(p).starts_with('.') {
            let stem = PathBuf::from(p.with_extension("").to_string_lossy().to_lowercase());
            map.entry(stem).or_default().push(p.to_path_buf());
        }
    }
    let mut out = vec![];
    for (_, mut files) in map {
        if cancel.load(Ordering::Relaxed) {
            return Err(Error::Cancelled);
        }
        files.sort_by_key(|p| (!is_raw(p), ext_of(p) == "xmp", p.clone()));
        if ext_of(&files[0]) == "xmp" {
            continue;
        }
        let shot = probe_file(&files[0]).map(|p| p.shot).unwrap_or_default();
        let bytes = files.iter().filter_map(|p| std::fs::metadata(p).ok()).map(|m| m.len()).sum();
        out.push(Shoot { files, shot, bytes });
    }
    out.sort_by(|a, b| (a.shot.taken, &a.files[0]).cmp(&(b.shot.taken, &b.files[0])));
    Ok(out)
}

fn is_known(db: &Db, s: &Shoot) -> bool {
    let size = std::fs::metadata(&s.files[0]).map(|m| m.len()).unwrap_or(0);
    db.was_ingested(&name_of(&s.files[0]), size, s.shot.taken.unwrap_or(0)).unwrap_or(false)
}

fn place(o: &Options, s: &Shoot, seq: u32) -> Result<(PathBuf, String)> {
    let stem = s.files[0].file_stem().map(|x| x.to_string_lossy().into_owned()).unwrap_or_default();
    let c = Context { shot: &s.shot, stem: &stem, seq, job: o.job.trim() };
    Ok((safe_folder(&expand(&o.folder, &c)?), safe_name(&expand(&o.name, &c)?)))
}

fn check(o: &Options) -> Vec<String> {
    let mut v = vec![];
    let real = |p: &Path| std::fs::canonicalize(p).ok();
    let src = real(&o.source);
    let mut seen = vec![];
    for d in [Some(&o.dest), o.second.as_ref()].into_iter().flatten() {
        match real(d) {
            None => v.push(format!("{} is not available. Choose another destination.", d.display())),
            Some(r) => {
                if src.as_ref().is_some_and(|s| r.starts_with(s)) {
                    v.push("The destination is inside the source. Choose a folder outside it.".into());
                }
                if seen.contains(&r) {
                    v.push("Both destinations are the same folder. Choose a different second one, or remove it.".into());
                }
                seen.push(r);
            }
        }
    }
    v
}

pub fn preview(o: &Options, shoots: &[Shoot], db: &Db) -> Preview {
    let mut p = Preview { problems: check(o), ..Default::default() };
    let mut seq = o.start;
    for s in shoots {
        if o.skip_known && is_known(db, s) {
            p.known += 1;
            continue;
        }
        p.shots += 1;
        p.files += s.files.len();
        p.bytes += s.bytes;
        match place(o, s, seq) {
            Ok((dir, stem)) => {
                if p.open.is_empty() {
                    p.open = o.dest.join(&dir).display().to_string();
                }
                if p.examples.len() < 4 {
                    let ext = s.files[0].extension().map(|e| e.to_string_lossy().into_owned()).unwrap_or_default();
                    p.examples.push((name_of(&s.files[0]), dir.join(format!("{stem}.{ext}")).display().to_string()));
                }
            }
            Err(e) => {
                p.problems.push(e.to_string());
                break;
            }
        }
        seq += 1;
        let t = s.shot.taken.and_then(chrono::DateTime::from_timestamp_millis).map(|t| t.format("%Y-%m-%d %H:%M").to_string());
        p.first = p.first.take().or(t.clone());
        p.last = t.or(p.last.take());
    }
    for d in [Some(&o.dest), o.second.as_ref()].into_iter().flatten() {
        if free_space(d).is_some_and(|f| f < p.bytes + (64 << 20)) {
            p.problems.push(format!("{} does not have enough free space for this card.", d.display()));
        }
    }
    p
}

/// Caption text with variables and codes filled in for one frame.
pub fn fill(fields: &Fields, shot: &Shot, stem: &str, seq: u32, job: &str, codes: &Codes) -> Result<Fields> {
    let c = Context { shot, stem, seq, job };
    let one = |s: &String| expand(&replace_codes(s, codes), &c);
    fields
        .iter()
        .map(|(k, v)| {
            let v = match v {
                Value::One(s) => Value::One(one(s)?),
                Value::Many(l) => {
                    let mut seen = HashSet::new();
                    let mut out = vec![];
                    for s in l {
                        // A code may stand for several keywords.
                        out.extend(one(s)?.split([',', ';']).map(|k| k.trim().to_string()).filter(|k| !k.is_empty() && seen.insert(k.to_lowercase())));
                    }
                    Value::Many(out)
                }
            };
            Ok((k.clone(), v))
        })
        .collect()
}

pub fn run(o: &Options, shoots: &[Shoot], db: &Db, codes: &Codes, cancel: &AtomicBool, mut tell: impl FnMut(Progress)) -> Result<Report> {
    if let Some(p) = preview(o, shoots, db).problems.first() {
        return Err(Error::invalid(p.clone()));
    }
    let todo: Vec<&Shoot> = shoots.iter().filter(|s| !(o.skip_known && is_known(db, s))).collect();
    let total_bytes = todo.iter().map(|s| s.bytes).sum();
    let mut r = Report::default();
    let mut bytes = 0;
    for (i, s) in todo.iter().enumerate() {
        let name = name_of(&s.files[0]);
        let seq = o.start + i as u32;
        let base = bytes;
        let mut last = std::time::Instant::now();
        tell(Progress { done: i, total: todo.len(), bytes, total_bytes, name: name.clone() });
        let res = one(o, s, seq, db, codes, cancel, &mut |n| {
            bytes += n;
            if last.elapsed().as_millis() > 100 {
                last = std::time::Instant::now();
                tell(Progress { done: i, total: todo.len(), bytes, total_bytes, name: name.clone() });
            }
        });
        bytes = base + s.bytes;
        match res {
            Ok((dir, fresh)) => {
                if r.open.is_empty() {
                    r.open = dir.display().to_string();
                }
                if fresh {
                    r.copied += 1;
                    r.files += s.files.len();
                    r.bytes += s.bytes;
                } else {
                    r.already_there += 1;
                }
            }
            Err(Error::Cancelled) => {
                r.cancelled = true;
                break;
            }
            Err(e) => r.failed.push((name.clone(), e.to_string())),
        }
    }
    tell(Progress { done: todo.len(), total: todo.len(), bytes: total_bytes, total_bytes, name: String::new() });
    Ok(r)
}

fn one(o: &Options, s: &Shoot, seq: u32, db: &Db, codes: &Codes, cancel: &AtomicBool, progress: &mut dyn FnMut(u64)) -> Result<(PathBuf, bool)> {
    let (dir, stem) = place(o, s, seq)?;
    let dirs: Vec<PathBuf> = [Some(&o.dest), o.second.as_ref()].into_iter().flatten().map(|d| d.join(&dir)).collect();
    let ext = |p: &Path| p.extension().map(|e| e.to_string_lossy().into_owned()).unwrap_or_default();
    let main = &s.files[0];
    let size = std::fs::metadata(main).map_err(|e| Error::io("Reading", main, e))?.len();

    // The very same file from an earlier, interrupted run: nothing to do.
    let same = |d: &PathBuf| {
        let t = d.join(format!("{stem}.{}", ext(main)));
        std::fs::metadata(&t).is_ok_and(|m| m.len() == size) && hash_file(&t, cancel).ok() == hash_file(main, cancel).ok()
    };
    if dirs.iter().all(same) {
        return Ok((dirs[0].clone(), false));
    }
    let mut exts: Vec<String> = s.files.iter().map(|p| ext(p)).collect();
    exts.push("xmp".into());
    let refs: Vec<&Path> = dirs.iter().map(PathBuf::as_path).collect();
    let stem = free_stem(&refs, &stem, &exts);
    let mut hash = None;
    for f in &s.files {
        let targets: Vec<PathBuf> = dirs.iter().map(|d| d.join(format!("{stem}.{}", ext(f)))).collect();
        let h = copy_verified(f, &targets, cancel, &mut *progress)?;
        hash.get_or_insert(h);
    }
    if !o.fields.is_empty() {
        let old = main.file_stem().map(|x| x.to_string_lossy().into_owned()).unwrap_or_default();
        let patch = Patch { fields: fill(&o.fields, &s.shot, &old, seq, o.job.trim(), codes)?, ..Default::default() };
        for d in &dirs {
            xmp::save(&d.join(format!("{stem}.{}", ext(main))), &patch)?;
        }
    }
    let _ = db.ingested(&name_of(main), size, s.shot.taken.unwrap_or(0), &dirs[0].display().to_string(), &hash.map(|h| h.to_hex().to_string()).unwrap_or_default());
    Ok((dirs[0].clone(), true))
}

#[derive(Clone, Debug, Serialize)]
pub struct Volume {
    pub path: String,
    pub label: String,
    pub camera: bool,
}

/// Removable drives, and any drive with a camera's DCIM folder.
#[cfg(windows)]
pub fn volumes() -> Vec<Volume> {
    use windows_sys::Win32::Storage::FileSystem::{GetDriveTypeW, GetLogicalDrives, GetVolumeInformationW};
    // SAFETY: takes no arguments.
    let mask = unsafe { GetLogicalDrives() };
    (0..26u8)
        .filter(|i| mask & (1 << i) != 0)
        .filter_map(|i| {
            let root = format!("{}:\\", (b'A' + i) as char);
            let w: Vec<u16> = root.encode_utf16().chain([0]).collect();
            // SAFETY: `w` is NUL-terminated.
            let kind = unsafe { GetDriveTypeW(w.as_ptr()) };
            if kind != 2 && kind != 3 {
                return None;
            }
            let camera = Path::new(&root).join("DCIM").is_dir();
            if kind == 3 && !camera {
                return None;
            }
            let mut name = [0u16; 261];
            // SAFETY: the buffer length matches; unused outputs may be null.
            let ok = unsafe {
                GetVolumeInformationW(w.as_ptr(), name.as_mut_ptr(), 261, std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut(), 0)
            };
            if ok == 0 {
                return None;
            }
            let end = name.iter().position(|c| *c == 0).unwrap_or(0);
            Some(Volume { path: root, label: String::from_utf16_lossy(&name[..end]), camera })
        })
        .collect()
}
#[cfg(not(windows))]
pub fn volumes() -> Vec<Volume> {
    vec![]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixtures::{Info, raw};
    use crate::image::{Image, Tags, encode};

    fn card(d: &Path) {
        let j = encode(&Image { w: 400, h: 300, rgb: vec![90; 400 * 300 * 3] }, 70, Tags { xmp: None, exif: None }).unwrap();
        for i in 0..4 {
            let inf = Info { make: "NIKON", model: "NIKON Z 8", lens: "85", time: format!("2026:06:20 14:0{i}:00"), sub: "0".into(), shutter: (1, 100), fnum: 28, iso: 100, focal: 85, orientation: 1 };
            std::fs::create_dir_all(d.join("DCIM/100")).unwrap();
            std::fs::write(d.join(format!("DCIM/100/DSC_{i}.NEF")), raw("nef", &inf, &j, &j, (400, 300))).unwrap();
        }
        std::fs::write(d.join("DCIM/100/DSC_0.JPG"), &j).unwrap();
    }
    fn opts(d: &Path) -> Options {
        for s in ["a", "b"] {
            std::fs::create_dir_all(d.join(s)).unwrap();
        }
        let mut fields = Fields::new();
        fields.insert("caption".into(), Value::One("\\m\\ on {date}".into()));
        fields.insert("keywords".into(), Value::Many(vec!["\\k\\".into(), "wedding".into()]));
        Options { source: d.join("card"), dest: d.join("a"), second: Some(d.join("b")), folder: "{yyyy}/{job}".into(), name: "{job}_{seq:3}".into(), job: "Miller".into(), start: 1, skip_known: true, fields }
    }
    static GO: AtomicBool = AtomicBool::new(false);

    #[test]
    fn copies_twice_renames_captions_and_skips_next_time() {
        let t = tempfile::tempdir().unwrap();
        let d = t.path();
        card(&d.join("card"));
        let o = opts(d);
        let db = Db::open(&d.join("db"), &d.join("db")).unwrap();
        let codes = crate::text::parse_codes("m\tThe Millers\nk\tbride, Wedding, cake");
        let sh = gather(&o.source, &GO).unwrap();
        assert_eq!(sh.len(), 4);
        let p = preview(&o, &sh, &db);
        assert!(p.problems.is_empty(), "{:?}", p.problems);
        let r = run(&o, &sh, &db, &codes, &GO, |_| {}).unwrap();
        assert_eq!((r.copied, r.files, r.failed.len()), (4, 5, 0));
        for s in ["a", "b"] {
            let f = d.join(s).join("2026/Miller");
            assert_eq!(std::fs::read(f.join("Miller_001.NEF")).unwrap(), std::fs::read(d.join("card/DCIM/100/DSC_0.NEF")).unwrap());
            assert!(f.join("Miller_001.JPG").exists() && f.join("Miller_004.NEF").exists());
            let x = xmp::load(&f.join("Miller_002.NEF")).unwrap().unwrap();
            assert_eq!(x.fields["caption"], Value::One("The Millers on 2026-06-20".into()));
            assert_eq!(x.fields["keywords"], Value::Many(vec!["bride".into(), "Wedding".into(), "cake".into()]));
        }
        assert_eq!(preview(&o, &sh, &db).known, 4);
        let again = Options { skip_known: false, ..o.clone() };
        assert_eq!(run(&again, &sh, &db, &codes, &GO, |_| {}).unwrap().already_there, 4);
        assert_eq!(std::fs::read_dir(d.join("card/DCIM/100")).unwrap().count(), 5, "card untouched");
    }

    #[test]
    fn name_clashes_get_a_new_name() {
        let t = tempfile::tempdir().unwrap();
        let d = t.path();
        card(&d.join("card"));
        let o = Options { name: "{job}".into(), second: None, ..opts(d) };
        let db = Db::open(&d.join("db"), &d.join("db")).unwrap();
        let sh = gather(&o.source, &GO).unwrap();
        assert_eq!(run(&o, &sh, &db, &Codes::new(), &GO, |_| {}).unwrap().copied, 4);
        assert_eq!(std::fs::read_dir(d.join("a/2026/Miller")).unwrap().filter(|e| e.as_ref().unwrap().path().extension().unwrap() == "NEF").count(), 4);
    }

    #[test]
    fn refuses_unsafe_destinations() {
        let t = tempfile::tempdir().unwrap();
        let d = t.path();
        card(&d.join("card"));
        let db = Db::open(&d.join("db"), &d.join("db")).unwrap();
        let sh = gather(&d.join("card"), &GO).unwrap();
        let o = opts(d);
        for bad in [
            Options { dest: d.join("card/DCIM"), ..o.clone() },
            Options { second: Some(d.join("a")), ..o.clone() },
            Options { dest: d.join("missing"), ..o.clone() },
            Options { name: "{oops}".into(), ..o.clone() },
        ] {
            assert!(run(&bad, &sh, &db, &Codes::new(), &GO, |_| {}).is_err());
        }
        let esc = Options { folder: "../../x".into(), second: None, ..o };
        run(&esc, &sh, &db, &Codes::new(), &GO, |_| {}).unwrap();
        assert!(d.join("a/x").is_dir());
    }
}
