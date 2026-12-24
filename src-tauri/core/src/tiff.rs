// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

//! Minimal, bounds-checked TIFF directory reader. Most RAW formats are TIFF inside.
use crate::source::Source;
use std::collections::HashSet;

pub struct Tiff<'a> {
    pub src: &'a dyn Source,
    pub base: u64,
    pub le: bool,
    pub first_ifd: u32,
}

#[derive(Clone, Copy, Debug)]
pub struct Entry {
    pub tag: u16,
    pub kind: u16,
    pub count: u32,
    /// Absolute position of the value bytes.
    pub pos: u64,
}

pub struct Ifd {
    pub entries: Vec<Entry>,
    pub next: u32,
}

impl Ifd {
    pub fn get(&self, tag: u16) -> Option<&Entry> {
        self.entries.iter().find(|e| e.tag == tag)
    }
}

fn unit(kind: u16) -> u64 {
    match kind {
        1 | 2 | 6 | 7 => 1,
        3 | 8 => 2,
        4 | 9 | 11 | 13 => 4,
        5 | 10 | 12 => 8,
        _ => 1,
    }
}

impl<'a> Tiff<'a> {
    pub fn open(src: &'a dyn Source, base: u64) -> Option<Self> {
        let h = src.read(base, 8).ok()?;
        let le = match &h[..2] {
            b"II" => true,
            b"MM" => false,
            _ => return None,
        };
        let mut t = Tiff { src, base, le, first_ifd: 0 };
        // 42 is TIFF, 0x55 Panasonic, "RO"/"RS" Olympus.
        if ![42, 0x55, 0x4f52, 0x5352].contains(&t.u16(&h[2..])) {
            return None;
        }
        t.first_ifd = t.u32(&h[4..]);
        Some(t)
    }
    pub fn u16(&self, b: &[u8]) -> u16 {
        let a = [b[0], b[1]];
        if self.le { u16::from_le_bytes(a) } else { u16::from_be_bytes(a) }
    }
    pub fn u32(&self, b: &[u8]) -> u32 {
        let a = [b[0], b[1], b[2], b[3]];
        if self.le { u32::from_le_bytes(a) } else { u32::from_be_bytes(a) }
    }
    pub fn ifd(&self, offset: u32) -> Option<Ifd> {
        if offset == 0 {
            return None;
        }
        let at = self.base + offset as u64;
        let n = self.u16(&self.src.read(at, 2).ok()?) as usize;
        if n == 0 || n > 2048 {
            return None;
        }
        let raw = self.src.read(at + 2, n * 12).ok()?;
        let entries = raw
            .as_chunks::<12>()
            .0
            .iter()
            .enumerate()
            .map(|(i, c)| {
                let (kind, count) = (self.u16(&c[2..]), self.u32(&c[4..]));
                let inline = unit(kind) * count as u64 <= 4;
                let pos = if inline { at + 2 + i as u64 * 12 + 8 } else { self.base + self.u32(&c[8..]) as u64 };
                Entry { tag: self.u16(c), kind, count, pos }
            })
            .collect();
        let next = self.src.read(at + 2 + n as u64 * 12, 4).map(|b| self.u32(&b)).unwrap_or(0);
        Some(Ifd { entries, next })
    }
    pub fn bytes(&self, e: &Entry, max: usize) -> Option<Vec<u8>> {
        let len = (unit(e.kind) * e.count as u64).min(max as u64) as usize;
        self.src.read(e.pos, len).ok()
    }
    pub fn ints(&self, e: &Entry) -> Vec<u32> {
        let Some(b) = self.bytes(e, 4096) else { return vec![] };
        match e.kind {
            3 | 8 => b.as_chunks::<2>().0.iter().map(|c| self.u16(c) as u32).collect(),
            4 | 9 | 13 => b.as_chunks::<4>().0.iter().map(|c| self.u32(c)).collect(),
            1 | 7 => b.iter().map(|&v| v as u32).collect(),
            _ => vec![],
        }
    }
    pub fn int(&self, ifd: &Ifd, tag: u16) -> Option<u32> {
        self.ints(ifd.get(tag)?).first().copied()
    }
    pub fn text(&self, ifd: &Ifd, tag: u16) -> Option<String> {
        let b = self.bytes(ifd.get(tag)?, 1024)?;
        let end = b.iter().position(|&c| c == 0).unwrap_or(b.len());
        let s = String::from_utf8_lossy(&b[..end]).trim().to_string();
        (!s.is_empty()).then_some(s)
    }
    pub fn ratio(&self, ifd: &Ifd, tag: u16) -> Option<f64> {
        let e = ifd.get(tag)?;
        let b = self.bytes(e, 8).filter(|b| b.len() == 8)?;
        let (n, d) = (self.u32(&b), self.u32(&b[4..]));
        let v = if e.kind == 10 { n as i32 as f64 / d as i32 as f64 } else { n as f64 / d as f64 };
        v.is_finite().then_some(v)
    }
    /// Main chain plus every SubIFD, guarded against loops.
    pub fn all_ifds(&self) -> Vec<Ifd> {
        let (mut out, mut seen, mut queue) = (vec![], HashSet::new(), vec![self.first_ifd]);
        while let Some(off) = queue.pop() {
            if out.len() >= 32 || !seen.insert(off) {
                continue;
            }
            let Some(ifd) = self.ifd(off) else { continue };
            if ifd.next != 0 {
                queue.push(ifd.next);
            }
            if let Some(e) = ifd.get(0x14a) {
                queue.extend(self.ints(e).into_iter().take(16));
            }
            out.push(ifd);
        }
        out
    }
}
