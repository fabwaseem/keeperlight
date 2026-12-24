// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

//! Catalogue: marks, unsaved sidecar changes, settings, thumbnails.
use crate::error::Result;
use crate::shortlist::Person;
use crate::xmp::Patch;
use parking_lot::Mutex;
use rusqlite::{Connection, OptionalExtension, params};
use std::path::Path;

/// Raise when faces are looked for differently, so old results are not mixed with new ones.
const PEOPLE_VERSION: i64 = 1;

pub struct Db {
    main: Mutex<Connection>,
    cache: Mutex<Connection>,
}

const MAIN: &[&str] = &["
    CREATE TABLE marks(path TEXT PRIMARY KEY, rating INTEGER NOT NULL, pick INTEGER NOT NULL, label TEXT NOT NULL, updated INTEGER NOT NULL);
    CREATE TABLE pending(path TEXT PRIMARY KEY, patch TEXT NOT NULL, error TEXT);
    CREATE TABLE settings(key TEXT PRIMARY KEY, value TEXT NOT NULL);
    CREATE TABLE recents(path TEXT PRIMARY KEY, opened INTEGER NOT NULL, frames INTEGER NOT NULL);
    CREATE TABLE ingested(name TEXT NOT NULL, size INTEGER NOT NULL, taken INTEGER NOT NULL, dest TEXT NOT NULL, hash TEXT NOT NULL, at INTEGER NOT NULL, PRIMARY KEY(name, size, taken));
"];
const CACHE: &[&str] = &["
    CREATE TABLE thumbs(path TEXT PRIMARY KEY, size INTEGER NOT NULL, mtime INTEGER NOT NULL, hash INTEGER NOT NULL, sharp REAL NOT NULL, used INTEGER NOT NULL, jpeg BLOB NOT NULL);
    CREATE INDEX thumbs_used ON thumbs(used);
", "
    CREATE TABLE people(path TEXT PRIMARY KEY, size INTEGER NOT NULL, mtime INTEGER NOT NULL, version INTEGER NOT NULL, found TEXT NOT NULL);
"];

fn open(path: &Path, steps: &[&str]) -> Result<Connection> {
    let c = Connection::open(path)?;
    c.busy_timeout(std::time::Duration::from_secs(5))?;
    c.pragma_update(None, "journal_mode", "WAL")?;
    c.pragma_update(None, "synchronous", "NORMAL")?;
    let have: usize = c.query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0))? as usize;
    for (i, sql) in steps.iter().enumerate().skip(have) {
        c.execute_batch(&format!("BEGIN;{sql};PRAGMA user_version={};COMMIT;", i + 1))?;
    }
    Ok(c)
}

pub fn now() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Marks {
    pub rating: i8,
    pub pick: i8,
    pub label: String,
}

pub struct ThumbInfo {
    pub hash: u64,
    pub sharp: f32,
}

impl Db {
    pub fn open(data: &Path, cache: &Path) -> Result<Self> {
        for d in [data, cache] {
            std::fs::create_dir_all(d).map_err(|e| crate::Error::io("Creating", d, e))?;
        }
        let thumbs = cache.join("thumbnails.db");
        // The cache can always be rebuilt, so a damaged one is replaced rather than reported.
        let c = open(&thumbs, CACHE).or_else(|_| {
            let _ = std::fs::remove_file(&thumbs);
            open(&thumbs, CACHE)
        })?;
        Ok(Db { main: Mutex::new(open(&data.join("keeperlight.db"), MAIN)?), cache: Mutex::new(c) })
    }

    pub fn marks(&self, paths: &[String]) -> Result<Vec<Option<Marks>>> {
        let c = self.main.lock();
        let mut q = c.prepare("SELECT rating, pick, label FROM marks WHERE path=?1")?;
        paths
            .iter()
            .map(|p| Ok(q.query_row([p], |r| Ok(Marks { rating: r.get(0)?, pick: r.get(1)?, label: r.get(2)? })).optional()?))
            .collect()
    }
    pub fn set_marks(&self, items: &[(String, Marks)]) -> Result<()> {
        let mut c = self.main.lock();
        let t = c.transaction()?;
        for (p, m) in items {
            t.execute(
                "INSERT INTO marks VALUES(?1,?2,?3,?4,?5) ON CONFLICT(path) DO UPDATE SET rating=?2,pick=?3,label=?4,updated=?5",
                params![p, m.rating, m.pick, m.label, now()],
            )?;
        }
        Ok(t.commit()?)
    }
    pub fn all_marks(&self) -> Result<Vec<(String, Marks)>> {
        let c = self.main.lock();
        let mut q = c.prepare("SELECT path, rating, pick, label FROM marks ORDER BY path")?;
        let v = q.query_map([], |r| Ok((r.get(0)?, Marks { rating: r.get(1)?, pick: r.get(2)?, label: r.get(3)? })))?;
        Ok(v.collect::<rusqlite::Result<_>>()?)
    }
    /// After a move: marks follow the file to its new place.
    pub fn moved(&self, pairs: &[(String, String)]) -> Result<()> {
        let mut c = self.main.lock();
        let t = c.transaction()?;
        for (a, b) in pairs {
            t.execute("UPDATE OR REPLACE marks SET path=?2 WHERE path=?1", [a, b])?;
            t.execute("UPDATE OR REPLACE pending SET path=?2 WHERE path=?1", [a, b])?;
        }
        Ok(t.commit()?)
    }

    pub fn add_pending(&self, path: &str, patch: &Patch) -> Result<Patch> {
        let mut c = self.main.lock();
        let t = c.transaction()?;
        let old: Option<String> = t.query_row("SELECT patch FROM pending WHERE path=?1", [path], |r| r.get(0)).optional()?;
        let mut p: Patch = old.and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default();
        p.merge(patch.clone());
        let json = serde_json::to_string(&p).unwrap_or_default();
        t.execute("INSERT INTO pending VALUES(?1,?2,NULL) ON CONFLICT(path) DO UPDATE SET patch=?2, error=NULL", [path, &json])?;
        t.commit()?;
        Ok(p)
    }
    pub fn pending(&self, path: &str) -> Result<Option<Patch>> {
        let s: Option<String> =
            self.main.lock().query_row("SELECT patch FROM pending WHERE path=?1", [path], |r| r.get(0)).optional()?;
        Ok(s.and_then(|s| serde_json::from_str(&s).ok()))
    }
    /// Clears the entry only when nothing newer was queued while the file was being written.
    pub fn written(&self, path: &str, patch: &Patch) -> Result<()> {
        let json = serde_json::to_string(patch).unwrap_or_default();
        self.main.lock().execute("DELETE FROM pending WHERE path=?1 AND patch=?2", [path, &json])?;
        Ok(())
    }
    pub fn write_failed(&self, path: &str, error: &str) -> Result<()> {
        self.main.lock().execute("UPDATE pending SET error=?2 WHERE path=?1", [path, error])?;
        Ok(())
    }
    pub fn forget_pending(&self, path: &str) -> Result<()> {
        self.main.lock().execute("DELETE FROM pending WHERE path=?1", [path])?;
        Ok(())
    }

    pub fn setting(&self, key: &str) -> Result<Option<String>> {
        Ok(self.main.lock().query_row("SELECT value FROM settings WHERE key=?1", [key], |r| r.get(0)).optional()?)
    }
    pub fn set_setting(&self, key: &str, value: &str) -> Result<()> {
        self.main.lock().execute("INSERT INTO settings VALUES(?1,?2) ON CONFLICT(key) DO UPDATE SET value=?2", [key, value])?;
        Ok(())
    }

    pub fn opened(&self, path: &str, frames: usize) -> Result<()> {
        self.main.lock().execute(
            "INSERT INTO recents VALUES(?1,?2,?3) ON CONFLICT(path) DO UPDATE SET opened=?2, frames=?3",
            params![path, now(), frames as i64],
        )?;
        Ok(())
    }
    pub fn recents(&self) -> Result<Vec<(String, i64, i64)>> {
        let c = self.main.lock();
        let mut q = c.prepare("SELECT path, opened, frames FROM recents ORDER BY opened DESC LIMIT 12")?;
        let v = q.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
        Ok(v.collect::<rusqlite::Result<_>>()?)
    }
    pub fn forget_recent(&self, path: &str) -> Result<()> {
        self.main.lock().execute("DELETE FROM recents WHERE path=?1", [path])?;
        Ok(())
    }

    pub fn was_ingested(&self, name: &str, size: u64, taken: i64) -> Result<bool> {
        Ok(self
            .main
            .lock()
            .query_row("SELECT 1 FROM ingested WHERE name=?1 AND size=?2 AND taken=?3", params![name, size as i64, taken], |_| Ok(()))
            .optional()?
            .is_some())
    }
    pub fn ingested(&self, name: &str, size: u64, taken: i64, dest: &str, hash: &str) -> Result<()> {
        self.main.lock().execute(
            "INSERT OR REPLACE INTO ingested VALUES(?1,?2,?3,?4,?5,?6)",
            params![name, size as i64, taken, dest, hash, now()],
        )?;
        Ok(())
    }

    /* ---------- Thumbnails ---------- */

    pub fn thumb_info(&self, files: &[(String, u64, i64)]) -> Result<Vec<Option<ThumbInfo>>> {
        let c = self.cache.lock();
        let mut q = c.prepare("SELECT hash, sharp FROM thumbs WHERE path=?1 AND size=?2 AND mtime=?3")?;
        files
            .iter()
            .map(|(p, s, m)| {
                Ok(q.query_row(params![p, *s as i64, m], |r| Ok(ThumbInfo { hash: r.get::<_, i64>(0)? as u64, sharp: r.get(1)? }))
                    .optional()?)
            })
            .collect()
    }
    pub fn thumb(&self, path: &str) -> Result<Option<Vec<u8>>> {
        Ok(self.cache.lock().query_row("SELECT jpeg FROM thumbs WHERE path=?1", [path], |r| r.get(0)).optional()?)
    }
    #[allow(clippy::type_complexity)]
    pub fn put_thumbs(&self, items: &[(String, u64, i64, u64, f32, std::sync::Arc<Vec<u8>>)]) -> Result<()> {
        let mut c = self.cache.lock();
        let t = c.transaction()?;
        for (p, s, m, h, sharp, j) in items {
            t.execute(
                "INSERT OR REPLACE INTO thumbs VALUES(?1,?2,?3,?4,?5,?6,?7)",
                params![p, *s as i64, m, *h as i64, sharp, now(), j.as_slice()],
            )?;
        }
        Ok(t.commit()?)
    }
    /// What was found in each file, None when it was not looked at yet or changed since.
    pub fn people(&self, files: &[(String, u64, i64)]) -> Result<Vec<Option<Vec<Person>>>> {
        let c = self.cache.lock();
        let mut q = c.prepare("SELECT found FROM people WHERE path=?1 AND size=?2 AND mtime=?3 AND version=?4")?;
        files
            .iter()
            .map(|(p, s, m)| {
                let t: Option<String> = q.query_row(params![p, *s as i64, m, PEOPLE_VERSION], |r| r.get(0)).optional()?;
                Ok(t.and_then(|t| serde_json::from_str(&t).ok()))
            })
            .collect()
    }
    pub fn put_people(&self, items: &[(String, u64, i64, Vec<Person>)]) -> Result<()> {
        let mut c = self.cache.lock();
        let t = c.transaction()?;
        for (p, s, m, v) in items {
            let v = serde_json::to_string(v).unwrap_or_else(|_| "[]".into());
            t.execute("INSERT OR REPLACE INTO people VALUES(?1,?2,?3,?4,?5)", params![p, *s as i64, m, PEOPLE_VERSION, v])?;
        }
        Ok(t.commit()?)
    }
    /// Drops the least recently used thumbnails above `limit` bytes.
    pub fn prune(&self, limit: u64) -> Result<u64> {
        let c = self.cache.lock();
        let mut total: i64 = c.query_row("SELECT COALESCE(SUM(LENGTH(jpeg)),0) FROM thumbs", [], |r| r.get(0))?;
        while total > limit as i64 {
            let n = c.execute("DELETE FROM thumbs WHERE path IN (SELECT path FROM thumbs ORDER BY used LIMIT 500)", [])?;
            if n == 0 {
                break;
            }
            total = c.query_row("SELECT COALESCE(SUM(LENGTH(jpeg)),0) FROM thumbs", [], |r| r.get(0))?;
        }
        Ok(total as u64)
    }
    pub fn clear_thumbs(&self) -> Result<()> {
        self.cache.lock().execute_batch("DELETE FROM thumbs; DELETE FROM people; VACUUM;")?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn db() -> (tempfile::TempDir, Db) {
        let d = tempfile::tempdir().unwrap();
        let b = Db::open(d.path(), d.path()).unwrap();
        (d, b)
    }

    #[test]
    fn pending_changes_merge_and_clear_only_when_current() {
        let (_d, b) = db();
        let one = b.add_pending("p", &Patch { rating: Some(2), ..Default::default() }).unwrap();
        let two = b.add_pending("p", &Patch { label: Some("Red".into()), ..Default::default() }).unwrap();
        assert_eq!((two.rating, two.label.as_deref()), (Some(2), Some("Red")));
        b.written("p", &one).unwrap();
        assert_eq!(b.pending("p").unwrap(), Some(two.clone()));
        b.written("p", &two).unwrap();
        assert_eq!(b.pending("p").unwrap(), None);
    }

    #[test]
    fn reopening_keeps_data_and_replaces_a_damaged_cache() {
        let (d, b) = db();
        b.set_marks(&[("x".into(), Marks { rating: 4, pick: 1, label: "Blue".into() })]).unwrap();
        b.moved(&[("x".into(), "y".into())]).unwrap();
        drop(b);
        for f in ["thumbnails.db-wal", "thumbnails.db-shm"] {
            let _ = std::fs::remove_file(d.path().join(f));
        }
        std::fs::write(d.path().join("thumbnails.db"), vec![7u8; 9000]).unwrap();
        let b = Db::open(d.path(), d.path()).unwrap();
        assert_eq!(b.marks(&["x".into(), "y".into()]).unwrap()[1].as_ref().unwrap().rating, 4);
        assert!(b.thumb("x").unwrap().is_none());
    }

    #[test]
    fn prune_respects_limit() {
        let (_d, b) = db();
        let j = std::sync::Arc::new(vec![0u8; 1000]);
        let v: Vec<_> = (0..1200).map(|i| (format!("{i}"), 1, 1, 0, 0.0, j.clone())).collect();
        b.put_thumbs(&v).unwrap();
        assert!(b.prune(500_000).unwrap() <= 500_000);
    }
}
