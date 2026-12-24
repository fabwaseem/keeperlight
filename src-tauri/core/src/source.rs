// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

//! Bounded random access reads. Plain reads rather than mmap: pulling a card out
//! while a mapped page is touched would crash the process.
use std::fs::File;
use std::io;
use std::path::Path;

/// More than any camera's largest embedded JPEG.
const MOST: usize = 512 << 20;

pub trait Source {
    fn len(&self) -> u64;
    fn read_some(&self, offset: u64, buf: &mut [u8]) -> io::Result<usize>;

    fn is_empty(&self) -> bool {
        self.len() == 0
    }
    fn read(&self, offset: u64, len: usize) -> io::Result<Vec<u8>> {
        if offset.checked_add(len as u64).is_none_or(|end| end > self.len()) {
            return Err(io::Error::new(io::ErrorKind::UnexpectedEof, "points outside the file"));
        }
        // A damaged or hostile file may claim that gigabytes of it are the preview.
        if len > MOST {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "claims an impossibly large part"));
        }
        let mut buf = vec![0; len];
        let mut done = 0;
        while done < len {
            let n = self.read_some(offset + done as u64, &mut buf[done..])?;
            if n == 0 {
                return Err(io::ErrorKind::UnexpectedEof.into());
            }
            done += n;
        }
        Ok(buf)
    }
    /// Like `read` but shortened at the end of the file.
    fn read_upto(&self, offset: u64, len: usize) -> io::Result<Vec<u8>> {
        let avail = self.len().saturating_sub(offset).min(len as u64) as usize;
        self.read(offset, avail)
    }
}

/// File with a read-ahead window over its head, where nearly all metadata lives.
pub struct FileSource {
    file: File,
    len: u64,
    head: Vec<u8>,
}

const HEAD: usize = 256 * 1024;

impl FileSource {
    pub fn open(path: &Path) -> io::Result<Self> {
        let file = File::open(path)?;
        let len = file.metadata()?.len();
        let mut s = FileSource { file, len, head: Vec::new() };
        s.head = s.read_upto(0, HEAD)?;
        Ok(s)
    }
}

#[cfg(windows)]
fn read_at(f: &File, buf: &mut [u8], off: u64) -> io::Result<usize> {
    std::os::windows::fs::FileExt::seek_read(f, buf, off)
}
#[cfg(unix)]
fn read_at(f: &File, buf: &mut [u8], off: u64) -> io::Result<usize> {
    std::os::unix::fs::FileExt::read_at(f, buf, off)
}

impl Source for FileSource {
    fn len(&self) -> u64 {
        self.len
    }
    fn read_some(&self, offset: u64, buf: &mut [u8]) -> io::Result<usize> {
        let end = offset + buf.len() as u64;
        if end <= self.head.len() as u64 {
            buf.copy_from_slice(&self.head[offset as usize..end as usize]);
            return Ok(buf.len());
        }
        read_at(&self.file, buf, offset)
    }
}

impl Source for &[u8] {
    fn len(&self) -> u64 {
        <[u8]>::len(self) as u64
    }
    fn read_some(&self, offset: u64, buf: &mut [u8]) -> io::Result<usize> {
        let start = (offset as usize).min(<[u8]>::len(self));
        let n = buf.len().min(<[u8]>::len(self) - start);
        buf[..n].copy_from_slice(&self[start..start + n]);
        Ok(n)
    }
}
