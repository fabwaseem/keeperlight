// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

//! Decode workers, look-ahead and the memory-bounded pixel cache.
use crate::analysis::{Metrics, measure};
use crate::error::{Error, Result};
use crate::image::{self, Image, Tags};
use crate::probe::{Probe, probe_file};
use parking_lot::{Condvar, Mutex, RwLock};
use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};

pub const THUMB_EDGE: u32 = 448;
const ANALYSIS_EDGE: u32 = 1000;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum View {
    /// Whole picture, long edge at most this many pixels.
    Fit(u32),
    /// Every pixel of the largest picture in the file.
    Full,
}
pub type Key = (u32, View);

/// Decodes sensor data for files whose embedded previews are missing or tiny.
pub trait RawFallback: Send + Sync {
    fn decode(&self, path: &std::path::Path) -> Result<Image>;
}

pub struct FrameSrc {
    pub path: PathBuf,
    /// A camera JPEG shot with the RAW; used when the RAW has no usable preview.
    pub companion: Option<PathBuf>,
    probe: OnceLock<std::result::Result<Probe, String>>,
}

impl FrameSrc {
    pub fn new(path: PathBuf, companion: Option<PathBuf>) -> Self {
        FrameSrc { path, companion, probe: OnceLock::new() }
    }
    pub fn probe(&self) -> Result<&Probe> {
        self.probe
            .get_or_init(|| probe_file(&self.path).map_err(|e| e.to_string()))
            .as_ref()
            .map_err(|e| Error::Invalid(e.clone()))
    }

    fn load(&self, want: Option<u32>, raw: Option<&dyn RawFallback>) -> Result<Image> {
        let p = self.probe()?;
        let edge = want.unwrap_or(u32::MAX);
        // A slightly smaller preview beats decoding the full picture.
        let best = p.best_for(edge.saturating_mul(17) / 20);
        let sensor = p.shot.width.max(p.shot.height);
        let enough = best.is_some_and(|b| match want {
            Some(e) => b.edge() >= (e / 2).min(1000),
            None => b.edge() * 2 >= sensor,
        });
        if !enough {
            if let Some(img) = self.companion_image(want) {
                return Ok(img);
            }
            if let Some(img) = raw.and_then(|r| r.decode(&self.path).ok()) {
                let mut img = want.map(|e| image::resize(&img, e)).unwrap_or(img);
                // A developed picture should look like the one the camera showed, not flatter.
                if let Some(look) = p.previews.last().and_then(|b| image::decode(&self.path, *b, Some(THUMB_EDGE), p.shot.adobe_rgb).ok()) {
                    image::match_tones(&mut img, &look);
                }
                return Ok(image::orient(img, p.shot.orientation));
            }
        }
        let b = best.ok_or_else(|| Error::image(&self.path, "the file is damaged, or its RAW format is not supported yet"))?;
        let img = image::decode(&self.path, b, want, p.shot.adobe_rgb)?;
        let img = match want {
            Some(e) if img.edge() > e => image::resize(&img, e),
            _ => img,
        };
        Ok(image::orient(img, p.orientation_for(&b)))
    }

    fn companion_image(&self, want: Option<u32>) -> Option<Image> {
        FrameSrc::new(self.companion.clone()?, None).load(want, None).ok()
    }
}

/* ---------- Cache ---------- */

pub struct Lru<K, V> {
    map: HashMap<K, (V, usize, u64)>,
    bytes: usize,
    pub budget: usize,
    tick: u64,
}

impl<K: std::hash::Hash + Eq + Copy, V: Clone> Lru<K, V> {
    pub fn new(budget: usize) -> Self {
        Lru { map: HashMap::new(), bytes: 0, budget, tick: 0 }
    }
    pub fn get(&mut self, k: &K) -> Option<V> {
        self.tick += 1;
        let t = self.tick;
        self.map.get_mut(k).map(|e| {
            e.2 = t;
            e.0.clone()
        })
    }
    pub fn has(&self, k: &K) -> bool {
        self.map.contains_key(k)
    }
    pub fn put(&mut self, k: K, v: V, bytes: usize) {
        if bytes > self.budget {
            return;
        }
        self.tick += 1;
        if let Some(old) = self.map.insert(k, (v, bytes, self.tick)) {
            self.bytes -= old.1;
        }
        self.bytes += bytes;
        self.shrink();
    }
    pub fn shrink(&mut self) {
        while self.bytes > self.budget {
            let Some(k) = self.map.iter().min_by_key(|e| e.1.2).map(|e| *e.0) else { break };
            if let Some(e) = self.map.remove(&k) {
                self.bytes -= e.1;
            }
        }
    }
    pub fn clear(&mut self) {
        self.map.clear();
        self.bytes = 0;
    }
    pub fn bytes(&self) -> usize {
        self.bytes
    }
    pub fn len(&self) -> usize {
        self.map.len()
    }
    pub fn is_empty(&self) -> bool {
        self.map.is_empty()
    }
}

/* ---------- Queue ---------- */

type Done<T> = Box<dyn FnOnce(Result<T>) + Send>;

struct Job {
    key: Key,
    rank: i64,
    waiters: Vec<Done<Arc<Image>>>,
}

#[derive(Clone)]
pub struct Analysed {
    pub id: u32,
    pub thumb: Arc<Vec<u8>>,
    pub metrics: Metrics,
}
pub type Sink = Arc<dyn Fn(u32, Result<Analysed>) + Send + Sync>;

#[derive(Default)]
struct Queue {
    jobs: Vec<Job>,
    running: HashMap<Key, Vec<Done<Arc<Image>>>>,
    /// Thumbnails somebody is looking at right now; newest first.
    urgent: Vec<u32>,
    background: VecDeque<u32>,
    analysing: usize,
    seq: i64,
}

struct Shared {
    frames: RwLock<Arc<Vec<Arc<FrameSrc>>>>,
    queue: Mutex<Queue>,
    wake: Condvar,
    fit: Mutex<Lru<Key, Arc<Image>>>,
    full: Mutex<Lru<Key, Arc<Image>>>,
    sink: RwLock<Option<Sink>>,
    generation: AtomicU64,
    stop: AtomicBool,
    raw: Option<Box<dyn RawFallback>>,
    background_max: usize,
}

pub struct Pipeline {
    s: Arc<Shared>,
}

#[derive(Debug, Clone, Copy, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CacheStats {
    pub bytes: usize,
    pub budget: usize,
    pub fits: usize,
    pub fulls: usize,
}

const AHEAD: i64 = 1 << 40;

impl Pipeline {
    pub fn new(workers: usize, budget: usize, raw: Option<Box<dyn RawFallback>>) -> Self {
        let workers = workers.max(2);
        let s = Arc::new(Shared {
            frames: RwLock::default(),
            queue: Mutex::default(),
            wake: Condvar::new(),
            fit: Mutex::new(Lru::new(budget / 5 * 2)),
            full: Mutex::new(Lru::new(budget / 5 * 3)),
            sink: RwLock::new(None),
            generation: AtomicU64::new(0),
            stop: AtomicBool::new(false),
            raw,
            // Two workers always stay free for what the user is looking at.
            background_max: workers.saturating_sub(2).max(1),
        });
        for i in 0..workers {
            let s = s.clone();
            let _ = std::thread::Builder::new().name(format!("decode-{i}")).spawn(move || worker(&s));
        }
        Pipeline { s }
    }

    /// Replaces the frame list. Work for the old list is dropped.
    pub fn load(&self, frames: Vec<Arc<FrameSrc>>, sink: Sink) -> u64 {
        let dropped = {
            let mut q = self.s.queue.lock();
            *self.s.frames.write() = Arc::new(frames);
            *self.s.sink.write() = Some(sink);
            self.s.fit.lock().clear();
            self.s.full.lock().clear();
            q.urgent.clear();
            q.background.clear();
            self.s.generation.fetch_add(1, Ordering::SeqCst);
            std::mem::take(&mut q.jobs)
        };
        for j in dropped {
            for w in j.waiters {
                w(Err(Error::Cancelled));
            }
        }
        self.s.generation.load(Ordering::SeqCst)
    }
    pub fn generation(&self) -> u64 {
        self.s.generation.load(Ordering::SeqCst)
    }
    pub fn frame(&self, id: u32) -> Option<Arc<FrameSrc>> {
        self.s.frames.read().get(id as usize).cloned()
    }
    pub fn set_budget(&self, budget: usize) {
        for (c, n) in [(&self.s.fit, 2), (&self.s.full, 3)] {
            let mut c = c.lock();
            c.budget = budget / 5 * n;
            c.shrink();
        }
    }
    pub fn stats(&self) -> CacheStats {
        let (a, b) = (self.s.fit.lock(), self.s.full.lock());
        CacheStats { bytes: a.bytes() + b.bytes(), budget: a.budget + b.budget, fits: a.len(), fulls: b.len() }
    }

    fn cached(&self, k: &Key) -> Option<Arc<Image>> {
        cached(&self.s, k)
    }

    /// Calls `done` as soon as the pixels exist; immediately when cached.
    pub fn request(&self, key: Key, done: impl FnOnce(Result<Arc<Image>>) + Send + 'static) {
        if let Some(i) = self.cached(&key) {
            return done(Ok(i));
        }
        let mut q = self.s.queue.lock();
        if let Some(w) = q.running.get_mut(&key) {
            w.push(Box::new(done));
            return;
        }
        q.seq += 1;
        let rank = -q.seq;
        match q.jobs.iter_mut().find(|j| j.key == key) {
            Some(j) => {
                j.rank = rank;
                j.waiters.push(Box::new(done));
            }
            None => q.jobs.push(Job { key, rank, waiters: vec![Box::new(done)] }),
        }
        drop(q);
        self.s.wake.notify_one();
    }

    pub fn get(&self, key: Key) -> Result<Arc<Image>> {
        let (tx, rx) = crossbeam_channel::bounded(1);
        self.request(key, move |r| {
            let _ = tx.send(r);
        });
        rx.recv().unwrap_or(Err(Error::Cancelled))
    }

    /// Pixels without keeping them, for work that goes through many frames.
    pub fn passing(&self, id: u32, view: View) -> Result<Arc<Image>> {
        if let Some(i) = self.cached(&(id, view)) {
            return Ok(i);
        }
        guard(|| pixels(&self.s, (id, view)))
    }

    /// Nearest first. Replaces the previous look-ahead list so stale work never piles up.
    pub fn look_ahead(&self, keys: &[Key]) {
        let mut q = self.s.queue.lock();
        q.jobs.retain(|j| !j.waiters.is_empty());
        for (i, k) in keys.iter().enumerate() {
            let cache = if k.1 == View::Full { &self.s.full } else { &self.s.fit };
            if !cache.lock().has(k) && !q.running.contains_key(k) && !q.jobs.iter().any(|j| j.key == *k) {
                q.jobs.push(Job { key: *k, rank: AHEAD + i as i64, waiters: vec![] });
            }
        }
        drop(q);
        self.s.wake.notify_all();
    }

    pub fn analyse(&self, ids: impl IntoIterator<Item = u32>) {
        self.s.queue.lock().background.extend(ids);
        self.s.wake.notify_all();
    }
    /// Moves these to the front of the thumbnail work.
    pub fn hurry(&self, ids: &[u32]) {
        let mut q = self.s.queue.lock();
        q.urgent.retain(|i| !ids.contains(i));
        q.urgent.extend(ids.iter().rev());
        drop(q);
        self.s.wake.notify_all();
    }
}

impl Drop for Pipeline {
    fn drop(&mut self) {
        self.s.stop.store(true, Ordering::SeqCst);
        self.s.wake.notify_all();
    }
}

fn cached(s: &Shared, k: &Key) -> Option<Arc<Image>> {
    if k.1 == View::Full { s.full.lock().get(k) } else { s.fit.lock().get(k) }
}

enum Work {
    Pixels(Key),
    Thumb(u32),
}

fn next(s: &Shared) -> Option<(Work, u64)> {
    let mut q = s.queue.lock();
    loop {
        if s.stop.load(Ordering::SeqCst) {
            return None;
        }
        let g = s.generation.load(Ordering::SeqCst);
        let best = q.jobs.iter().enumerate().min_by_key(|(_, j)| j.rank).map(|(i, j)| (i, j.rank));
        let thumbs_open = q.analysing < s.background_max;
        // Order: what is on screen, visible thumbnails, look-ahead, everything else.
        if let Some((i, rank)) = best
            && (rank < AHEAD || q.urgent.is_empty() || !thumbs_open) {
                let j = q.jobs.swap_remove(i);
                q.running.insert(j.key, j.waiters);
                return Some((Work::Pixels(j.key), g));
            }
        if thumbs_open
            && let Some(id) = q.urgent.pop().or_else(|| q.background.pop_front()) {
                q.analysing += 1;
                return Some((Work::Thumb(id), g));
            }
        s.wake.wait(&mut q);
    }
}

fn worker(s: &Shared) {
    while let Some((work, g)) = next(s) {
        match work {
            Work::Pixels(key) => {
                let r = guard(|| pixels(s, key));
                let waiters = {
                    let mut q = s.queue.lock();
                    if let (Ok(i), true) = (&r, s.generation.load(Ordering::SeqCst) == g) {
                        let cache = if key.1 == View::Full { &s.full } else { &s.fit };
                        cache.lock().put(key, i.clone(), i.rgb.len());
                    }
                    q.running.remove(&key).unwrap_or_default()
                };
                let msg = r.as_ref().err().map(|e| e.to_string());
                for w in waiters {
                    w(match (&r, &msg) {
                        (Ok(i), _) => Ok(i.clone()),
                        (_, m) => Err(Error::Invalid(m.clone().unwrap_or_default())),
                    });
                }
            }
            Work::Thumb(id) => {
                let r = guard(|| analyse(s, id));
                s.queue.lock().analysing -= 1;
                if s.generation.load(Ordering::SeqCst) == g {
                    let sink = s.sink.read().clone();
                    if let Some(f) = sink {
                        f(id, r);
                    }
                }
                s.wake.notify_one();
            }
        }
    }
}

/// A malformed file must never take a worker down with it.
fn guard<T>(f: impl FnOnce() -> Result<T>) -> Result<T> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(f))
        .unwrap_or_else(|_| Err(Error::invalid("This file could not be decoded. It may be damaged; the original was not changed.")))
}

fn frame(s: &Shared, id: u32) -> Result<Arc<FrameSrc>> {
    s.frames.read().get(id as usize).cloned().ok_or(Error::Cancelled)
}

fn pixels(s: &Shared, (id, view): Key) -> Result<Arc<Image>> {
    let f = frame(s, id)?;
    match view {
        View::Full => f.load(None, s.raw.as_deref()).map(Arc::new),
        View::Fit(edge) => {
            if let Some(full) = cached(s, &(id, View::Full)) {
                return Ok(Arc::new(image::resize(&full, edge)));
            }
            f.load(Some(edge), s.raw.as_deref()).map(Arc::new)
        }
    }
}

fn analyse(s: &Shared, id: u32) -> Result<Analysed> {
    let f = frame(s, id)?;
    let img = image::resize(&f.load(Some(ANALYSIS_EDGE), s.raw.as_deref())?, ANALYSIS_EDGE);
    let metrics = measure(&img);
    let thumb = image::encode(&image::resize(&img, THUMB_EDGE), 82, Tags { xmp: None, exif: None })
        .map_err(|e| Error::image(&f.path, e))?;
    Ok(Analysed { id, thumb: Arc::new(thumb), metrics })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lru_never_exceeds_budget_and_drops_oldest() {
        let mut c = Lru::new(100);
        for i in 0..50 {
            c.put(i, i, 30);
            assert!(c.bytes() <= 100);
        }
        assert_eq!(c.len(), 3);
        assert!(c.get(&47).is_some());
        c.put(99, 99, 30);
        assert!(c.has(&47) && !c.has(&48));
        c.put(7, 7, 101);
        assert!(!c.has(&7));
        c.put(99, 1, 10);
        assert_eq!(c.bytes(), 70);
    }

    fn folder(n: usize) -> (tempfile::TempDir, Vec<Arc<FrameSrc>>) {
        let d = tempfile::tempdir().unwrap();
        let v = (0..n)
            .map(|i| {
                let img = Image { w: 900, h: 600, rgb: (0..900 * 600 * 3).map(|k| ((k * (i + 1)) % 255) as u8).collect() };
                let p = d.path().join(format!("{i}.jpg"));
                std::fs::write(&p, image::encode(&img, 70, Tags { xmp: None, exif: None }).unwrap()).unwrap();
                Arc::new(FrameSrc::new(p, None))
            })
            .collect();
        (d, v)
    }

    #[test]
    fn serves_views_and_respects_budget() {
        let (_d, f) = folder(12);
        let p = Pipeline::new(4, 6_000_000, None);
        p.load(f, Arc::new(|_, _| {}));
        for id in 0..12 {
            let fit = p.get((id, View::Fit(450))).unwrap();
            assert_eq!((fit.w, fit.h), (450, 300));
            assert_eq!(p.get((id, View::Full)).unwrap().w, 900);
            assert!(p.stats().bytes <= 6_000_000);
        }
        assert!(p.get((99, View::Full)).is_err());
    }

    #[test]
    fn analyses_everything_and_reports_bad_files() {
        let (d, mut f) = folder(5);
        let bad = d.path().join("bad.jpg");
        std::fs::write(&bad, b"nope").unwrap();
        f.push(Arc::new(FrameSrc::new(bad, None)));
        let (tx, rx) = crossbeam_channel::unbounded();
        let p = Pipeline::new(3, 1 << 24, None);
        p.load(f, Arc::new(move |id, r| tx.send((id, r.is_ok())).unwrap()));
        p.analyse(0..6);
        let mut got: Vec<_> = (0..6).map(|_| rx.recv_timeout(std::time::Duration::from_secs(20)).unwrap()).collect();
        got.sort();
        assert_eq!(got, vec![(0, true), (1, true), (2, true), (3, true), (4, true), (5, false)]);
    }
}
