// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

//! Copy, move and write helpers that never overwrite a photo and never trust a copy unchecked.
use crate::error::{Error, Result, name_of};
use std::fs::{File, OpenOptions};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

const CHUNK: usize = 4 << 20;

/// Replaces `path` in one step, so a crash leaves either the old or the new file.
pub fn write_atomic(path: &Path, data: &[u8]) -> Result<()> {
    let tmp = path.with_file_name(format!(".{}.{}.kltmp", name_of(path), std::process::id()));
    let r = (|| {
        let mut f = OpenOptions::new().write(true).create(true).truncate(true).open(&tmp)?;
        f.write_all(data)?;
        f.sync_all()?;
        drop(f);
        std::fs::rename(&tmp, path)
    })();
    r.map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        Error::io("Writing", path, e)
    })
}

/// Rename that fails when the target exists. `std::fs::rename` would replace it.
#[cfg(windows)]
pub fn rename_new(from: &Path, to: &Path) -> std::io::Result<()> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::{MOVEFILE_WRITE_THROUGH, MoveFileExW};
    let w = |p: &Path| p.as_os_str().encode_wide().chain([0]).collect::<Vec<u16>>();
    // SAFETY: both buffers are NUL-terminated and outlive the call.
    let ok = unsafe { MoveFileExW(w(from).as_ptr(), w(to).as_ptr(), MOVEFILE_WRITE_THROUGH) };
    if ok == 0 { Err(std::io::Error::last_os_error()) } else { Ok(()) }
}
#[cfg(not(windows))]
pub fn rename_new(from: &Path, to: &Path) -> std::io::Result<()> {
    std::fs::hard_link(from, to)?;
    std::fs::remove_file(from)
}

/// `IMG.jpg`, then `IMG-1.jpg`, and so on, checked across every folder in `dirs`.
pub fn free_stem(dirs: &[&Path], stem: &str, exts: &[String]) -> String {
    let taken = |s: &str| dirs.iter().any(|d| exts.iter().any(|e| d.join(format!("{s}.{e}")).exists()));
    if !taken(stem) {
        return stem.to_string();
    }
    (1..).map(|i| format!("{stem}-{i}")).find(|s| !taken(s)).unwrap_or_default()
}

pub fn hash_file(path: &Path, cancel: &AtomicBool) -> Result<blake3::Hash> {
    let mut h = blake3::Hasher::new();
    read_all(path, true, cancel, |b| {
        h.update(b);
        Ok(())
    })?;
    Ok(h.finalize())
}

/// 4 KiB-aligned buffer, required for reads that bypass the Windows file cache.
struct Aligned {
    v: Vec<u8>,
    at: usize,
}
impl Aligned {
    fn new() -> Self {
        let v = vec![0; CHUNK + 4096];
        let at = v.as_ptr().align_offset(4096).min(4096);
        Aligned { v, at }
    }
    fn get(&mut self) -> &mut [u8] {
        &mut self.v[self.at..self.at + CHUNK]
    }
}

/// `direct` reads what is really on the disk instead of what Windows still remembers.
fn read_all(path: &Path, direct: bool, cancel: &AtomicBool, mut f: impl FnMut(&[u8]) -> Result<()>) -> Result<()> {
    let err = |e| Error::io("Reading", path, e);
    let mut file = if direct { open_direct(path) } else { File::open(path) }.map_err(err)?;
    let mut buf = Aligned::new();
    loop {
        if cancel.load(Ordering::Relaxed) {
            return Err(Error::Cancelled);
        }
        let n = file.read(buf.get()).map_err(err)?;
        if n == 0 {
            return Ok(());
        }
        f(&buf.get()[..n])?;
    }
}

#[cfg(windows)]
fn open_direct(path: &Path) -> std::io::Result<File> {
    use std::os::windows::fs::OpenOptionsExt;
    const NO_BUFFERING: u32 = 0x2000_0000;
    OpenOptions::new().read(true).custom_flags(NO_BUFFERING).open(path).or_else(|_| File::open(path))
}
#[cfg(not(windows))]
fn open_direct(path: &Path) -> std::io::Result<File> {
    File::open(path)
}

struct Part(PathBuf, bool);
impl Drop for Part {
    fn drop(&mut self) {
        if !self.1 {
            let _ = std::fs::remove_file(&self.0);
        }
    }
}

/// Copies `src` to every target at once, reads each copy back from disk and compares
/// checksums. Targets appear under their final name only after they passed.
pub fn copy_verified(src: &Path, targets: &[PathBuf], cancel: &AtomicBool, mut progress: impl FnMut(u64)) -> Result<blake3::Hash> {
    let meta = std::fs::metadata(src).map_err(|e| Error::io("Reading", src, e))?;
    let mut parts = vec![];
    for t in targets {
        if let Some(d) = t.parent() {
            std::fs::create_dir_all(d).map_err(|e| Error::io("Creating", d, e))?;
        }
        let p = t.with_file_name(format!("{}.klpart", name_of(t)));
        let f = OpenOptions::new().write(true).create(true).truncate(true).open(&p).map_err(|e| Error::io("Writing", &p, e))?;
        parts.push((Part(p, false), f));
    }
    let mut h = blake3::Hasher::new();
    read_all(src, false, cancel, |b| {
        h.update(b);
        for (p, f) in &mut parts {
            f.write_all(b).map_err(|e| Error::io("Writing", &p.0, e))?;
        }
        progress(b.len() as u64);
        Ok(())
    })?;
    let want = h.finalize();
    for ((part, f), t) in parts.iter_mut().zip(targets) {
        if let Ok(m) = meta.modified() {
            let _ = f.set_modified(m);
        }
        f.sync_all().map_err(|e| Error::io("Writing", &part.0, e))?;
        if hash_file(&part.0, cancel)? != want {
            return Err(Error::invalid(format!(
                "{} did not match the original after copying, so the bad copy was removed. Try another card reader or drive.",
                name_of(t)
            )));
        }
    }
    for ((mut part, f), t) in parts.into_iter().zip(targets) {
        drop(f);
        rename_new(&part.0, t).map_err(|e| Error::io("Naming", t, e))?;
        part.1 = true;
    }
    Ok(want)
}

/// Moves without overwriting. Across drives the original goes only after a verified copy.
pub fn move_file(from: &Path, to: &Path, cancel: &AtomicBool) -> Result<()> {
    if let Some(d) = to.parent() {
        std::fs::create_dir_all(d).map_err(|e| Error::io("Creating", d, e))?;
    }
    match rename_new(from, to) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::CrossesDevices || e.raw_os_error() == Some(17) => {
            copy_verified(from, &[to.to_path_buf()], cancel, |_| {})?;
            std::fs::remove_file(from).map_err(|e| Error::io("Removing the original of", from, e))
        }
        Err(e) => Err(Error::io("Moving", from, e)),
    }
}

#[cfg(windows)]
pub fn free_space(dir: &Path) -> Option<u64> {
    use std::os::windows::ffi::OsStrExt;
    let w: Vec<u16> = dir.as_os_str().encode_wide().chain([0]).collect();
    let mut n = 0u64;
    // SAFETY: `w` is NUL-terminated, `n` is a valid out pointer, the rest may be null.
    let ok = unsafe {
        windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW(w.as_ptr(), &mut n, std::ptr::null_mut(), std::ptr::null_mut())
    };
    (ok != 0).then_some(n)
}
#[cfg(not(windows))]
pub fn free_space(_: &Path) -> Option<u64> {
    None
}

/// Lets the current thread run only when nothing more urgent does.
pub fn give_way() {
    #[cfg(windows)]
    {
        use windows_sys::Win32::System::Threading::{GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_BELOW_NORMAL};
        // SAFETY: the pseudo handle always names the calling thread. A failure only means normal priority.
        unsafe {
            SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_BELOW_NORMAL);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    static GO: AtomicBool = AtomicBool::new(false);

    #[test]
    fn copies_to_two_places_and_keeps_time() {
        let d = tempfile::tempdir().unwrap();
        let s = d.path().join("a.nef");
        let data: Vec<u8> = (0..5_000_123u32).map(|i| (i * 7) as u8).collect();
        std::fs::write(&s, &data).unwrap();
        let old = std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1_700_000_000);
        File::options().write(true).open(&s).unwrap().set_modified(old).unwrap();
        let t = [d.path().join("x/1.nef"), d.path().join("y/1.nef")];
        let mut seen = 0;
        copy_verified(&s, &t, &GO, |n| seen += n).unwrap();
        assert_eq!(seen, data.len() as u64);
        for p in &t {
            assert_eq!(std::fs::read(p).unwrap(), data);
            assert_eq!(std::fs::metadata(p).unwrap().modified().unwrap(), old);
            assert_eq!(std::fs::read_dir(p.parent().unwrap()).unwrap().count(), 1);
        }
    }

    #[test]
    fn existing_files_are_never_replaced() {
        let d = tempfile::tempdir().unwrap();
        let (a, b) = (d.path().join("a"), d.path().join("b"));
        std::fs::write(&a, "new").unwrap();
        std::fs::write(&b, "precious").unwrap();
        assert!(copy_verified(&a, std::slice::from_ref(&b), &GO, |_| {}).is_err());
        assert!(move_file(&a, &b, &GO).is_err());
        assert_eq!(std::fs::read_to_string(&b).unwrap(), "precious");
        assert_eq!(std::fs::read_to_string(&a).unwrap(), "new");
        assert_eq!(std::fs::read_dir(d.path()).unwrap().count(), 2);
    }

    #[test]
    fn cancelling_leaves_nothing_behind() {
        let d = tempfile::tempdir().unwrap();
        let s = d.path().join("s");
        std::fs::write(&s, vec![1; 100]).unwrap();
        let stop = AtomicBool::new(true);
        let t = d.path().join("out/s");
        assert!(matches!(copy_verified(&s, &[t], &stop, |_| {}), Err(Error::Cancelled)));
        assert_eq!(std::fs::read_dir(d.path().join("out")).unwrap().count(), 0);
        assert!(s.exists());
    }

    #[test]
    fn free_stem_looks_at_all_folders_and_types() {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(d.path().join("a.jpg"), "").unwrap();
        std::fs::write(d.path().join("a-1.xmp"), "").unwrap();
        let e = ["nef".to_string(), "jpg".into(), "xmp".into()];
        assert_eq!(free_stem(&[d.path()], "a", &e), "a-2");
        assert_eq!(free_stem(&[d.path()], "b", &e), "b");
    }
}
