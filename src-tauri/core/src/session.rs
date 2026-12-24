// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

//! One opened folder: its frames, marks, groups and background analysis.
use crate::analysis::{GroupRule, Item, group};
use crate::db::{Db, Marks};
use crate::error::{Error, Result, name_of};
use crate::pipeline::{Analysed, FrameSrc, Pipeline, View};
use crate::probe::{Shot, ext_of, is_jpeg, is_raw};
use crate::shortlist::{self, Person, Proposal};
use crate::xmp::{self, Sidecar};
use parking_lot::{Mutex, RwLock};
use serde::Serialize;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Frame {
    pub id: u32,
    pub name: String,
    /// Folder below the opened one, empty at the top.
    pub folder: String,
    pub size: u64,
    pub raw: bool,
    pub companion: Option<String>,
    pub shot: Shot,
    pub rating: i8,
    pub pick: i8,
    pub label: String,
    pub sharp: Option<f32>,
    pub error: Option<String>,
    /// Long edge of the largest embedded picture; smaller than the sensor on some cameras.
    pub preview_edge: u32,
    /// Milliseconds added to the camera's own time in `shot.taken`.
    pub clock: i64,
    #[serde(skip)]
    pub path: PathBuf,
    #[serde(skip)]
    pub mtime: i64,
    #[serde(skip)]
    pub hash: Option<u64>,
}
impl Frame {
    pub fn key(&self) -> String {
        self.path.display().to_string()
    }
    /// Two bodies of one model differ by serial number.
    pub fn body(&self) -> String {
        format!("{}|{}", self.shot.model.as_deref().unwrap_or(""), self.shot.serial.as_deref().unwrap_or(""))
    }
    fn set_clock(&mut self, ms: i64) {
        self.shot.taken = self.shot.taken.map(|t| t - self.clock + ms);
        self.clock = ms;
    }
}

#[derive(Clone, Serialize)]
#[serde(tag = "type", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum Event {
    /// Everything found, before any file was read.
    Listed { generation: u64, folder: String, frames: Vec<Frame> },
    Read { frames: Vec<Frame>, done: usize, total: usize },
    Analysed { items: Vec<(u32, f32)>, failed: Vec<(u32, String)>, done: usize, total: usize },
    /// `left` frames were not looked at yet.
    Groups { groups: Vec<Vec<u32>>, left: usize },
}
pub type Emit = Arc<dyn Fn(Event) + Send + Sync>;

/// Camera body to milliseconds its clock is behind.
pub type Clocks = HashMap<String, i64>;
/// Ten years covers a camera that was never set.
const MAX_CLOCK: i64 = 10 * 366 * 86_400_000;
fn clocks_key(root: &Path) -> String {
    format!("clocks:{}", root.display())
}

/// Faces for the shortlist are judged at this size: quick, and enough for a group of twenty.
const SCAN_EDGE: u32 = 1600;

pub struct Session {
    pub generation: u64,
    pub root: PathBuf,
    pub frames: RwLock<Vec<Frame>>,
    pub rule: Mutex<GroupRule>,
    clocks: Mutex<Clocks>,
    people: RwLock<HashMap<u32, Vec<Person>>>,
    groups: RwLock<Vec<Vec<u32>>>,
    stop: AtomicBool,
}

struct Found {
    path: PathBuf,
    size: u64,
    mtime: i64,
    companion: Option<PathBuf>,
}

/// RAW and JPEG files under `root`, a RAW and its same-named JPEG counted as one.
fn scan(root: &Path, deep: bool) -> Result<Vec<Found>> {
    std::fs::read_dir(root).map_err(|e| Error::io("Opening", root, e))?;
    let mut by_stem: HashMap<PathBuf, Vec<(PathBuf, u64, i64)>> = HashMap::new();
    for e in walkdir::WalkDir::new(root).max_depth(if deep { 12 } else { 1 }).into_iter().flatten() {
        let p = e.path();
        if !e.file_type().is_file() || !(is_raw(p) || is_jpeg(p)) || name_of(p).starts_with('.') {
            continue;
        }
        let Ok(m) = e.metadata() else { continue };
        let t = m.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_millis() as i64);
        let stem = PathBuf::from(p.with_extension("").to_string_lossy().to_lowercase());
        by_stem.entry(stem).or_default().push((p.to_path_buf(), m.len(), t));
    }
    let mut out = vec![];
    for (_, mut v) in by_stem {
        v.sort_by_key(|x| (!is_raw(&x.0), x.0.clone()));
        let raws = v.iter().filter(|x| is_raw(&x.0)).count();
        if raws == 1 && v.len() == 2 {
            let jpg = v.pop().map(|x| x.0);
            if let Some((path, size, mtime)) = v.pop() {
                out.push(Found { path, size, mtime, companion: jpg });
            }
        } else {
            out.extend(v.into_iter().map(|(path, size, mtime)| Found { path, size, mtime, companion: None }));
        }
    }
    out.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(out)
}

/// Marks from the sidecar win, except where this app still has an unwritten change.
fn combine(db: Option<Marks>, side: Option<&Sidecar>, pending: bool) -> Marks {
    let known = db.unwrap_or_default();
    let Some(s) = side.filter(|_| !pending) else { return known };
    let rejected = s.rating == Some(-1) || s.pick == Some(-1);
    Marks {
        // "Rejected" replaces the stars in the file, so the last known ones come from the catalogue.
        rating: match s.rating {
            Some(r) if r >= 0 => r,
            _ => known.rating,
        },
        pick: if rejected { -1 } else { s.pick.unwrap_or(if known.pick == -1 { 0 } else { known.pick }) },
        label: s.label.clone().unwrap_or_default(),
    }
}

impl Session {
    pub fn open(root: &Path, deep: bool, rule: GroupRule, db: Arc<Db>, pipe: Arc<Pipeline>, emit: Emit, ready: impl Fn(u32) + Send + Sync + 'static) -> Result<Arc<Session>> {
        let found = scan(root, deep)?;
        let keys: Vec<String> = found.iter().map(|f| f.path.display().to_string()).collect();
        let marks = db.marks(&keys)?;
        let files: Vec<_> = found.iter().zip(&keys).map(|(f, k)| (k.clone(), f.size, f.mtime)).collect();
        let thumbs = db.thumb_info(&files)?;
        let people = db.people(&files)?.into_iter().enumerate().filter_map(|(i, p)| Some((i as u32, p?))).collect();
        let mut sources = vec![];
        let frames: Vec<Frame> = found
            .into_iter()
            .zip(marks)
            .zip(thumbs)
            .enumerate()
            .map(|(i, ((f, m), t))| {
                sources.push(Arc::new(FrameSrc::new(f.path.clone(), f.companion.clone())));
                let m = m.unwrap_or_default();
                Frame {
                    id: i as u32,
                    name: name_of(&f.path),
                    folder: f.path.parent().and_then(|p| p.strip_prefix(root).ok()).map(|p| p.display().to_string()).unwrap_or_default(),
                    size: f.size,
                    raw: is_raw(&f.path),
                    companion: f.companion.as_deref().map(name_of),
                    shot: Shot::default(),
                    rating: m.rating,
                    pick: m.pick,
                    label: m.label,
                    sharp: t.as_ref().map(|t| t.sharp),
                    error: None,
                    preview_edge: 0,
                    clock: 0,
                    mtime: f.mtime,
                    hash: t.map(|t| t.hash),
                    path: f.path,
                }
            })
            .collect();
        let clocks = db.setting(&clocks_key(root))?.and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default();
        db.opened(&root.display().to_string(), frames.len())?;

        let (tx, rx) = crossbeam_channel::unbounded::<(u32, Result<Analysed>)>();
        let generation = pipe.load(sources.clone(), Arc::new(move |id, r| {
            let _ = tx.send((id, r));
        }));
        let s = Arc::new(Session {
            generation,
            root: root.to_path_buf(),
            frames: RwLock::new(frames.clone()),
            rule: Mutex::new(rule),
            clocks: Mutex::new(clocks),
            people: RwLock::new(people),
            groups: RwLock::default(),
            stop: AtomicBool::new(false),
        });
        emit(Event::Listed { generation, folder: root.display().to_string(), frames: frames.clone() });

        let todo: Vec<u32> = frames.iter().filter(|f| f.hash.is_none()).map(|f| f.id).collect();
        let me = s.clone();
        let _ = std::thread::Builder::new().name("folder".into()).spawn(move || {
            me.read_all(&sources, &db, &emit);
            me.regroup(&emit);
            // In the order of the day, so its first moments are finished first.
            let mut todo = todo;
            {
                let all = me.frames.read();
                todo.sort_by_key(|i| all.get(*i as usize).map_or(i64::MAX, |f| f.shot.taken.unwrap_or(i64::MAX)));
            }
            pipe.analyse(todo.iter().copied());
            me.collect(rx, todo.len(), &db, &emit, &ready);
        });
        Ok(s)
    }

    pub fn close(&self) {
        self.stop.store(true, Ordering::SeqCst);
    }

    fn read_all(&self, src: &[Arc<FrameSrc>], db: &Db, emit: &Emit) {
        let next = AtomicUsize::new(0);
        let (tx, rx) = crossbeam_channel::unbounded();
        let total = src.len();
        std::thread::scope(|sc| {
            for _ in 0..6 {
                let (tx, next) = (tx.clone(), &next);
                sc.spawn(move || {
                    loop {
                        let i = next.fetch_add(1, Ordering::Relaxed);
                        let Some(f) = src.get(i).filter(|_| !self.stop.load(Ordering::Relaxed)) else { break };
                        let side = xmp::load(&f.path);
                        let _ = f.probe();
                        if tx.send((i, side)).is_err() {
                            break;
                        }
                    }
                });
            }
            drop(tx);
            let (mut done, mut batch) = (0, vec![]);
            while let Ok((i, side)) = rx.recv() {
                done += 1;
                let mut all = self.frames.write();
                let Some(f) = all.get_mut(i) else { continue };
                let inner = match src[i].probe() {
                    Ok(p) => {
                        f.shot = p.shot.clone();
                        f.clock = 0;
                        let ms = self.clocks.lock().get(&f.body()).copied().unwrap_or(0);
                        f.set_clock(ms);
                        f.preview_edge = p.previews.last().map_or(0, |e| e.edge());
                        p.xmp.as_deref().and_then(|x| xmp::parse(x).ok())
                    }
                    Err(e) => {
                        f.error = Some(e.to_string());
                        None
                    }
                };
                let pending = db.pending(&f.key()).ok().flatten().is_some();
                let known = Marks { rating: f.rating, pick: f.pick, label: f.label.clone() };
                let side = match side {
                    Ok(s) => s,
                    Err(e) => {
                        f.error = Some(e.to_string());
                        None
                    }
                };
                // A rating stored inside the photo counts only when nothing newer exists.
                let fresh = known == Marks::default();
                let m = combine(Some(known), side.as_ref().or(inner.as_ref().filter(|_| fresh)), pending);
                (f.rating, f.pick, f.label) = (m.rating, m.pick, m.label);
                batch.push(f.clone());
                drop(all);
                if batch.len() >= 400 || (done == total) || (done < 200 && batch.len() >= 60) {
                    emit(Event::Read { frames: std::mem::take(&mut batch), done, total });
                }
            }
        });
    }

    fn collect(&self, rx: crossbeam_channel::Receiver<(u32, Result<Analysed>)>, total: usize, db: &Db, emit: &Emit, ready: &dyn Fn(u32)) {
        let mut done = 0;
        let mut grouped = std::time::Instant::now();
        loop {
            // Wait for one, then take whatever else has piled up.
            let Ok(first) = rx.recv() else { return };
            let mut got = vec![first];
            std::thread::sleep(std::time::Duration::from_millis(60));
            got.extend(rx.try_iter().take(200));
            if self.stop.load(Ordering::Relaxed) {
                return;
            }
            let (mut items, mut failed, mut rows) = (vec![], vec![], vec![]);
            let mut all = self.frames.write();
            for (id, r) in got {
                let Some(f) = all.get_mut(id as usize) else { continue };
                match r {
                    Ok(a) => {
                        done += f.hash.is_none() as usize;
                        f.hash = Some(a.metrics.hash);
                        f.sharp = Some(a.metrics.sharp);
                        items.push((id, a.metrics.sharp));
                        rows.push((f.key(), f.size, f.mtime, a.metrics.hash, a.metrics.sharp, a.thumb));
                    }
                    Err(e) => {
                        done += f.error.is_none() as usize;
                        let e = e.to_string();
                        f.error.get_or_insert_with(|| e.clone());
                        failed.push((id, e));
                    }
                }
            }
            drop(all);
            if let Err(e) = db.put_thumbs(&rows) {
                tracing::warn!("thumbnail cache: {e}");
            }
            for id in items.iter().map(|i| i.0).chain(failed.iter().map(|f| f.0)) {
                ready(id);
            }
            emit(Event::Analysed { items, failed, done: done.min(total), total });
            if done >= total || grouped.elapsed().as_millis() > 1500 {
                self.regroup(emit);
                grouped = std::time::Instant::now();
            }
        }
    }

    pub fn regroup(&self, emit: &Emit) {
        let mut cams: HashMap<String, u32> = HashMap::new();
        let items: Vec<Item> = self
            .frames
            .read()
            .iter()
            .map(|f| {
                let body = f.body();
                let n = cams.len() as u32;
                Item { id: f.id, taken: f.shot.taken, camera: *cams.entry(body).or_insert(n), hash: f.hash }
            })
            .collect();
        let groups = group(&items, *self.rule.lock());
        *self.groups.write() = groups.clone();
        let left = self.frames.read().iter().filter(|f| f.hash.is_none() && f.error.is_none()).count();
        emit(Event::Groups { groups, left });
    }

    /// Corrects the clocks of whole cameras and remembers it for this folder. Photos are not changed.
    /// Returns the frames whose time moved.
    pub fn set_clocks(&self, new: Clocks, db: &Db) -> Result<Vec<Frame>> {
        if new.len() > 64 || new.values().any(|v| v.abs() > MAX_CLOCK) {
            return Err(Error::invalid("The clocks differ by more than ten years. Choose two photos of the same moment."));
        }
        let new: Clocks = new.into_iter().filter(|(_, v)| *v != 0).collect();
        db.set_setting(&clocks_key(&self.root), &serde_json::to_string(&new).unwrap_or_default())?;
        // Same order of locks as the reader threads.
        let mut all = self.frames.write();
        let mut moved = vec![];
        for f in all.iter_mut() {
            let ms = new.get(&f.body()).copied().unwrap_or(0);
            if ms != f.clock {
                f.set_clock(ms);
                moved.push(f.clone());
            }
        }
        *self.clocks.lock() = new;
        Ok(moved)
    }

    /// Frames whose faces were not looked for yet, out of all that can be shown.
    pub fn unseen(&self) -> (Vec<u32>, usize) {
        let known = self.people.read();
        let all = self.frames.read();
        let good = all.iter().filter(|f| f.error.is_none());
        let mut todo: Vec<u32> = good.clone().filter(|f| !known.contains_key(&f.id)).map(|f| f.id).collect();
        // Bursts first: only there do faces decide between frames.
        let burst: HashSet<u32> = self.groups.read().iter().flatten().copied().collect();
        todo.sort_by_key(|id| !burst.contains(id));
        (todo, good.count())
    }

    /// Looks for faces in the whole folder. What is found is kept, so stopping loses nothing.
    pub fn scan_faces(&self, pipe: &Pipeline, db: &Db, stop: &AtomicBool, tell: impl Fn(usize, usize)) -> Result<()> {
        let (todo, total) = self.unseen();
        let before = total - todo.len();
        tell(before, total);
        let next = AtomicUsize::new(0);
        let (tx, rx) = crossbeam_channel::unbounded();
        std::thread::scope(|sc| {
            let workers = std::thread::available_parallelism().map_or(2, |n| n.get() / 2).clamp(2, 6);
            for _ in 0..workers {
                let (tx, next, todo) = (tx.clone(), &next, &todo);
                sc.spawn(move || {
                    crate::faces::quietly();
                    while let Some(id) = todo.get(next.fetch_add(1, Ordering::Relaxed)) {
                        if stop.load(Ordering::Relaxed) || self.stop.load(Ordering::Relaxed) {
                            break;
                        }
                        // A frame that cannot be read counts as one without faces.
                        let found = pipe.passing(*id, View::Fit(SCAN_EDGE)).and_then(|i| crate::faces::glance(&i));
                        if let Err(e) = &found {
                            tracing::warn!("faces: {e}");
                        }
                        if tx.send((*id, found.unwrap_or_default())).is_err() {
                            break;
                        }
                    }
                });
            }
            drop(tx);
            let (mut done, mut rows) = (before, vec![]);
            let mut last = std::time::Instant::now();
            while let Ok((id, v)) = rx.recv() {
                done += 1;
                if let Ok(f) = self.frame(id) {
                    rows.push((f.key(), f.size, f.mtime, v.clone()));
                }
                self.people.write().insert(id, v);
                if last.elapsed().as_millis() > 250 {
                    db.put_people(&std::mem::take(&mut rows))?;
                    tell(done, total);
                    last = std::time::Instant::now();
                }
            }
            db.put_people(&rows)?;
            tell(done, total);
            Ok(())
        })
    }

    pub fn shortlist(&self, want: usize) -> Proposal {
        let people = self.people.read();
        let mut cams: HashMap<String, u32> = HashMap::new();
        let shots: Vec<_> = self
            .frames
            .read()
            .iter()
            .map(|f| {
                let n = cams.len() as u32;
                shortlist::Shot {
                    id: f.id,
                    taken: f.shot.taken,
                    hash: f.hash,
                    sharp: f.sharp.unwrap_or(0.0),
                    pick: f.pick,
                    rating: f.rating,
                    broken: f.hash.is_none() && f.error.is_some(),
                    people: people.get(&f.id).cloned(),
                    camera: *cams.entry(f.body()).or_insert(n),
                    name: f.name.clone(),
                }
            })
            .collect();
        shortlist::propose(&shots, &self.groups.read(), want)
    }

    pub fn frame(&self, id: u32) -> Result<Frame> {
        self.frames.read().get(id as usize).cloned().ok_or_else(|| Error::invalid("That frame is no longer in the open folder."))
    }
}

/// Extensions that travel with a photo.
pub fn family(f: &Frame) -> Vec<PathBuf> {
    let mut v = vec![f.path.clone()];
    if let Some(c) = &f.companion {
        v.push(f.path.with_file_name(c));
    }
    let x = xmp::sidecar_path(&f.path);
    if x.exists() {
        v.push(x);
    }
    v
}
pub fn exts(files: &[PathBuf]) -> Vec<String> {
    files.iter().map(|p| if ext_of(p).is_empty() { String::new() } else { p.extension().map(|e| e.to_string_lossy().into_owned()).unwrap_or_default() }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn raw_and_jpeg_pairs_count_once() {
        let d = tempfile::tempdir().unwrap();
        for f in ["a.NEF", "A.jpg", "b.jpg", "c.cr3", "c.nef", "c.jpg", "note.txt", "._a.nef"] {
            std::fs::write(d.path().join(f), "x").unwrap();
        }
        std::fs::create_dir(d.path().join("sub")).unwrap();
        std::fs::write(d.path().join("sub/d.arw"), "x").unwrap();
        let v = scan(d.path(), true).unwrap();
        let names: Vec<_> = v.iter().map(|f| (name_of(&f.path), f.companion.is_some())).collect();
        assert_eq!(names.len(), 6, "{names:?}");
        assert!(names.contains(&("a.NEF".into(), true)));
        assert_eq!(scan(d.path(), false).unwrap().len(), 5);
        assert!(scan(&d.path().join("gone"), true).is_err());
    }

    #[test]
    fn a_corrected_clock_moves_one_camera_and_is_remembered() {
        let d = tempfile::tempdir().unwrap();
        let shots = d.path().join("shoot");
        std::fs::create_dir(&shots).unwrap();
        let img = crate::image::Image { w: 64, h: 64, rgb: vec![90; 64 * 64 * 3] };
        let jpg = crate::image::encode(&img, 80, crate::image::Tags { xmp: None, exif: None }).unwrap();
        for n in ["a.jpg", "b.jpg"] {
            std::fs::write(shots.join(n), &jpg).unwrap();
        }
        let db = Arc::new(Db::open(&d.path().join("data"), &d.path().join("cache")).unwrap());
        let open = || Session::open(&shots, false, GroupRule::default(), db.clone(), Arc::new(Pipeline::new(2, 1 << 20, None)), Arc::new(|_| {}), |_| {}).unwrap();
        let s = open();
        // Let the reader finish before pretending these came from two cameras.
        while s.frames.read().iter().any(|f| f.preview_edge == 0) {
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        for (f, serial) in s.frames.write().iter_mut().zip(["1", "2"]) {
            (f.shot.serial, f.shot.taken) = (Some(serial.into()), Some(1_000_000));
        }
        let moved = s.set_clocks(Clocks::from([("|2".into(), -3_600_000)]), &db).unwrap();
        assert_eq!(moved.iter().map(|f| (f.id, f.shot.taken)).collect::<Vec<_>>(), [(1, Some(-2_600_000))]);
        assert!(s.set_clocks(Clocks::from([("|2".into(), i64::MAX)]), &db).is_err());
        assert_eq!(open().clocks.lock().get("|2"), Some(&-3_600_000));
        let back = s.set_clocks(Clocks::new(), &db).unwrap();
        assert_eq!((back.len(), back[0].shot.taken, back[0].clock), (1, Some(1_000_000), 0));
    }

    #[test]
    fn sidecar_wins_unless_a_change_is_waiting() {
        let db = Marks { rating: 3, pick: 1, label: "Red".into() };
        let side = Sidecar { rating: Some(-1), ..Default::default() };
        let m = combine(Some(db.clone()), Some(&side), false);
        assert_eq!((m.rating, m.pick, m.label.as_str()), (3, -1, ""));
        assert_eq!(combine(Some(db.clone()), Some(&side), true), db);
        assert_eq!(combine(Some(db.clone()), None, false), db);
        let un = Sidecar { rating: Some(2), ..Default::default() };
        assert_eq!(combine(Some(Marks { pick: -1, ..db }), Some(&un), false).pick, 0);
    }
}
