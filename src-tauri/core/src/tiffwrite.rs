// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

//! Little TIFF writer, used for EXIF in exported JPEGs.

pub enum Val {
    Text(String),
    Short(Vec<u16>),
    Long(Vec<u32>),
    Ratio(u32, u32),
    Undef(Vec<u8>),
    /// Offset to a nested directory.
    Dir(Vec<(u16, Val)>),
    /// Offset to raw bytes stored elsewhere in the file.
    Blob(Vec<u8>),
}

/// Little-endian TIFF. Offsets are relative to `base` bytes before the header.
pub fn tiff(dirs: Vec<Vec<(u16, Val)>>, magic: u16) -> Vec<u8> {
    let mut out = b"II".to_vec();
    out.extend(magic.to_le_bytes());
    out.extend(8u32.to_le_bytes());
    let n = dirs.len();
    let mut link = 4;
    for (i, d) in dirs.into_iter().enumerate() {
        let at = out.len() as u32;
        out[link..link + 4].copy_from_slice(&at.to_le_bytes());
        link = dir(&mut out, d);
        if i + 1 == n {
            break;
        }
    }
    out
}

fn dir(out: &mut Vec<u8>, mut entries: Vec<(u16, Val)>) -> usize {
    entries.sort_by_key(|e| e.0);
    let start = out.len();
    out.extend((entries.len() as u16).to_le_bytes());
    out.resize(start + 2 + entries.len() * 12 + 4, 0);
    let next = out.len() - 4;
    for (i, (tag, v)) in entries.into_iter().enumerate() {
        let (kind, count, data): (u16, u32, Vec<u8>) = match v {
            Val::Text(s) => (2, s.len() as u32 + 1, [s.as_bytes(), &[0]].concat()),
            Val::Short(v) => (3, v.len() as u32, v.iter().flat_map(|x| x.to_le_bytes()).collect()),
            Val::Long(v) => (4, v.len() as u32, v.iter().flat_map(|x| x.to_le_bytes()).collect()),
            Val::Ratio(a, b) => (5, 1, [a.to_le_bytes(), b.to_le_bytes()].concat()),
            Val::Undef(b) => (7, b.len() as u32, b),
            Val::Dir(d) => {
                let at = out.len() as u32;
                dir(out, d);
                (4, 1, at.to_le_bytes().to_vec())
            }
            Val::Blob(b) => {
                let at = out.len() as u32;
                out.extend(b);
                (4, 1, at.to_le_bytes().to_vec())
            }
        };
        let e = start + 2 + i * 12;
        out[e..e + 2].copy_from_slice(&tag.to_le_bytes());
        out[e + 2..e + 4].copy_from_slice(&kind.to_le_bytes());
        out[e + 4..e + 8].copy_from_slice(&count.to_le_bytes());
        if data.len() <= 4 {
            out[e + 8..e + 8 + data.len()].copy_from_slice(&data);
        } else {
            let at = out.len() as u32;
            out[e + 8..e + 12].copy_from_slice(&at.to_le_bytes());
            out.extend(data);
        }
    }
    next
}

