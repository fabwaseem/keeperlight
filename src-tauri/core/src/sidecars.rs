// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

//! Background sidecar writer. Every change is stored in the catalogue first, so nothing is
//! lost when a card is read-only, a drive disappears or the app is closed.
use crate::db::Db;
use crate::error::Result;
use crate::xmp::{self, Patch};
use parking_lot::{Condvar, Mutex};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

pub type OnResult = Arc<dyn Fn(&str, std::result::Result<(), String>) + Send + Sync>;

#[derive(Default)]
struct State {
    queue: HashMap<String, Instant>,
    busy: HashSet<String>,
    flush: bool,
    stop: bool,
}
struct Shared {
    st: Mutex<State>,
    cv: Condvar,
    db: Arc<Db>,
    done: OnResult,
}
pub struct Writer {
    s: Arc<Shared>,
}

/// Quick successive marks on one frame become a single write.
const SETTLE: Duration = Duration::from_millis(350);

impl Writer {
    pub fn new(db: Arc<Db>, done: OnResult) -> Self {
        let s = Arc::new(Shared { st: Mutex::default(), cv: Condvar::new(), db, done });
        let t = s.clone();
        let _ = std::thread::Builder::new().name("sidecars".into()).spawn(move || run(&t));
        Writer { s }
    }
    /// Records the change; `write` false keeps it in the catalogue only.
    pub fn queue(&self, path: &str, patch: &Patch, write: bool) -> Result<()> {
        if !write {
            return Ok(());
        }
        self.s.db.add_pending(path, patch)?;
        self.retry(path);
        Ok(())
    }
    pub fn retry(&self, path: &str) {
        self.s.st.lock().queue.insert(path.into(), Instant::now() + SETTLE);
        self.s.cv.notify_all();
    }
    pub fn waiting(&self) -> usize {
        let s = self.s.st.lock();
        s.queue.len() + s.busy.len()
    }
    /// Writes everything now. Returns false when `max` ran out first.
    pub fn flush(&self, max: Duration) -> bool {
        let end = Instant::now() + max;
        let mut s = self.s.st.lock();
        s.flush = true;
        self.s.cv.notify_all();
        while !(s.queue.is_empty() && s.busy.is_empty()) {
            if self.s.cv.wait_until(&mut s, end).timed_out() {
                break;
            }
        }
        s.flush = false;
        s.queue.is_empty() && s.busy.is_empty()
    }
}
impl Drop for Writer {
    fn drop(&mut self) {
        self.s.st.lock().stop = true;
        self.s.cv.notify_all();
    }
}

fn run(s: &Shared) {
    let mut st = s.st.lock();
    loop {
        if st.stop {
            return;
        }
        let now = Instant::now();
        let due = st.queue.iter().filter(|(_, t)| st.flush || **t <= now).min_by_key(|(_, t)| **t).map(|(p, _)| p.clone());
        let Some(path) = due else {
            match st.queue.values().min().copied() {
                Some(t) => {
                    s.cv.wait_until(&mut st, t);
                }
                None => s.cv.wait(&mut st),
            }
            continue;
        };
        st.queue.remove(&path);
        st.busy.insert(path.clone());
        drop(st);
        // The file stays busy until its result is reported, so `flush` never returns too early.
        if let Some(r) = write(s, &path) {
            (s.done)(&path, r);
        }
        st = s.st.lock();
        st.busy.remove(&path);
        s.cv.notify_all();
    }
}

fn write(s: &Shared, path: &str) -> Option<std::result::Result<(), String>> {
    let patch = s.db.pending(path).ok().flatten()?;
    let photo = PathBuf::from(path);
    if !photo.exists() {
        let e = "The photo is not reachable right now. The change is kept and will be written next time you open this folder.";
        let _ = s.db.write_failed(path, e);
        return Some(Err(e.into()));
    }
    Some(match xmp::save(&photo, &patch) {
        Ok(()) => s.db.written(path, &patch).map_err(|e| e.to_string()),
        Err(e) => {
            let e = e.to_string();
            let _ = s.db.write_failed(path, &e);
            Err(e)
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn coalesces_writes_and_keeps_failures() {
        let d = tempfile::tempdir().unwrap();
        let db = Arc::new(Db::open(&d.path().join("db"), &d.path().join("db")).unwrap());
        let (tx, rx) = crossbeam_channel::unbounded();
        let w = Writer::new(db.clone(), Arc::new(move |p, r| tx.send((p.to_string(), r)).unwrap()));
        let a = d.path().join("a.nef");
        std::fs::write(&a, "raw").unwrap();
        let a = a.display().to_string();
        for i in 0..5 {
            w.queue(&a, &Patch { rating: Some(i), ..Default::default() }, true).unwrap();
        }
        assert!(w.flush(Duration::from_secs(10)));
        assert_eq!(rx.try_iter().filter(|x| x.1.is_ok()).count(), 1);
        assert_eq!(xmp::load(a.as_ref()).unwrap().unwrap().rating, Some(4));
        assert!(db.pending(&a).unwrap().is_none());

        let b = d.path().join("b.nef");
        std::fs::write(&b, "raw").unwrap();
        std::fs::write(d.path().join("b.xmp"), "broken").unwrap();
        let b = b.display().to_string();
        w.queue(&b, &Patch { rating: Some(2), ..Default::default() }, true).unwrap();
        assert!(w.flush(Duration::from_secs(10)));
        assert!(rx.recv_timeout(Duration::from_secs(5)).unwrap().1.is_err());
        assert_eq!(db.pending(&b).unwrap().unwrap().rating, Some(2));
    }
}
