// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

//! Writers for synthetic camera files. They follow each maker's published layout closely
//! enough to exercise the parsers, but they are not a substitute for real camera files.
#![allow(clippy::unwrap_used)]

use crate::tiffwrite::{Val, tiff};

#[derive(Clone)]
pub struct Info {
    pub make: &'static str,
    pub model: &'static str,
    pub lens: &'static str,
    /// "2026:06:20 14:03:11"
    pub time: String,
    pub sub: String,
    pub shutter: (u32, u32),
    pub fnum: u32,
    pub iso: u16,
    pub focal: u32,
    pub orientation: u16,
}

fn main_dir(i: &Info) -> Vec<(u16, Val)> {
    vec![
        (0x10f, Val::Text(i.make.into())),
        (0x110, Val::Text(i.model.into())),
        (0x112, Val::Short(vec![i.orientation])),
        (0x132, Val::Text(i.time.clone())),
    ]
}
fn exif_dir(i: &Info) -> Vec<(u16, Val)> {
    vec![
        (0x829a, Val::Ratio(i.shutter.0, i.shutter.1)),
        (0x829d, Val::Ratio(i.fnum, 10)),
        (0x8827, Val::Short(vec![i.iso])),
        (0x9003, Val::Text(i.time.clone())),
        (0x9291, Val::Text(i.sub.clone())),
        (0x920a, Val::Ratio(i.focal, 1)),
        (0xa001, Val::Short(vec![1])),
        (0xa434, Val::Text(i.lens.into())),
    ]
}

/// Adds EXIF to an existing JPEG stream.
pub fn jpeg(i: &Info, jpg: &[u8]) -> Vec<u8> {
    let mut d = main_dir(i);
    d.push((0x8769, Val::Dir(exif_dir(i))));
    let t = tiff(vec![d], 42);
    let mut out = vec![0xff, 0xd8, 0xff, 0xe1];
    out.extend((t.len() as u16 + 8).to_be_bytes());
    out.extend(b"Exif\0\0");
    out.extend(t);
    out.extend(&jpg[2..]);
    out
}

fn jpeg_ptr(b: &[u8]) -> [(u16, Val); 2] {
    [(0x202, Val::Long(vec![b.len() as u32])), (0x201, Val::Blob(b.to_vec()))]
}

/// `medium` and `large` are JPEG streams; `size` the sensor size in landscape.
pub fn raw(ext: &str, i: &Info, medium: &[u8], large: &[u8], size: (u32, u32)) -> Vec<u8> {
    let sensor = |mut d: Vec<(u16, Val)>| {
        d.extend([(0x100, Val::Long(vec![size.0])), (0x101, Val::Long(vec![size.1])), (0x103, Val::Short(vec![34892]))]);
        d
    };
    match ext {
        "raf" => {
            let j = jpeg(i, large);
            let mut out = b"FUJIFILMCCD-RAW 0201FF383501".to_vec();
            out.resize(160, 0);
            out[84..88].copy_from_slice(&160u32.to_be_bytes());
            out[88..92].copy_from_slice(&(j.len() as u32).to_be_bytes());
            out.extend(j);
            out
        }
        "cr3" => cr3(i, medium, large, size),
        "rw2" => {
            let mut d = main_dir(i);
            d.push((0x8769, Val::Dir(exif_dir(i))));
            d.push((0x2e, Val::Undef(jpeg(i, large))));
            tiff(vec![d], 0x55)
        }
        "orf" => {
            let mut note = b"OLYMPUS\0II\x03\0".to_vec();
            // Offsets inside the note count from its first byte.
            let mut cs = vec![];
            let at = 12 + 2 + 12 + 4;
            cs.extend(1u16.to_le_bytes());
            cs.extend(0x2020u16.to_le_bytes());
            cs.extend([13, 0, 1, 0, 0, 0]);
            cs.extend((at as u32).to_le_bytes());
            cs.extend([0; 4]);
            cs.extend(2u16.to_le_bytes());
            let data = at + 2 + 24 + 4;
            for (tag, v) in [(0x101u16, data as u32), (0x102, large.len() as u32)] {
                cs.extend(tag.to_le_bytes());
                cs.extend([4, 0, 1, 0, 0, 0]);
                cs.extend(v.to_le_bytes());
            }
            cs.extend([0; 4]);
            note.extend(cs);
            note.extend(large);
            let mut x = exif_dir(i);
            x.push((0x927c, Val::Undef(note)));
            let mut d = sensor(main_dir(i));
            d.push((0x8769, Val::Dir(x)));
            tiff(vec![d], 0x4f52)
        }
        "cr2" => {
            let mut d = main_dir(i);
            d.extend([
                (0x103, Val::Short(vec![6])),
                (0x111, Val::Blob(large.to_vec())),
                (0x117, Val::Long(vec![large.len() as u32])),
                (0x8769, Val::Dir(exif_dir(i))),
            ]);
            tiff(vec![d, jpeg_ptr(medium).into(), sensor(vec![])], 42)
        }
        // Sony keeps the screen-size JPEG first, full size in the third directory.
        "arw" => {
            let mut d = main_dir(i);
            d.extend(jpeg_ptr(medium));
            d.push((0x14a, Val::Dir(sensor(vec![]))));
            d.push((0x8769, Val::Dir(exif_dir(i))));
            tiff(vec![d, jpeg_ptr(large).into()], 42)
        }
        // NEF, DNG, PEF, SRW: previews in a SubIFD.
        _ => {
            let mut d = main_dir(i);
            d.push((0x8769, Val::Dir(exif_dir(i))));
            d.push((0x14a, Val::Dir(jpeg_ptr(large).into())));
            tiff(vec![d, jpeg_ptr(medium).into(), sensor(vec![])], 42)
        }
    }
}

fn bx(kind: &[u8; 4], body: Vec<u8>) -> Vec<u8> {
    let mut o = (body.len() as u32 + 8).to_be_bytes().to_vec();
    o.extend(kind);
    o.extend(body);
    o
}

fn cr3(i: &Info, medium: &[u8], large: &[u8], size: (u32, u32)) -> Vec<u8> {
    let hex = |s: &str| (0..16).map(|k| u8::from_str_radix(&s[k * 2..k * 2 + 2], 16).unwrap()).collect::<Vec<u8>>();
    let ftyp = bx(b"ftyp", b"crx \0\0\0\x01crx isom".to_vec());
    let mut one = main_dir(i);
    one.extend([(0x100, Val::Long(vec![size.0])), (0x101, Val::Long(vec![size.1]))]);
    let mut canon = hex("85c0b687820f11e08111f4ce462b6a48");
    canon.extend(bx(b"CMT1", tiff(vec![one], 42)));
    canon.extend(bx(b"CMT2", tiff(vec![exif_dir(i)], 42)));
    let build = |off: u64| {
        let mut stsz = vec![0; 4];
        stsz.extend((large.len() as u32).to_be_bytes());
        stsz.extend(1u32.to_be_bytes());
        let mut co = vec![0; 4];
        co.extend(1u32.to_be_bytes());
        co.extend(off.to_be_bytes());
        let stbl = bx(b"stbl", [bx(b"stsz", stsz), bx(b"co64", co)].concat());
        let trak = bx(b"trak", bx(b"mdia", bx(b"minf", stbl)));
        let moov = bx(b"moov", [bx(b"uuid", canon.clone()), trak].concat());
        let mut pv = hex("eaf42b5e1c984b88b9fbb7dc406e4d16");
        pv.extend([0; 8]);
        pv.extend(bx(b"PRVW", [vec![0; 16], medium.to_vec()].concat()));
        [ftyp.clone(), moov, bx(b"uuid", pv)].concat()
    };
    let head = build(0).len() as u64 + 8;
    [build(head), bx(b"mdat", large.to_vec())].concat()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::image::{Image, Tags, encode};
    use crate::probe::probe;

    fn flat(w: u32, h: u32) -> Vec<u8> {
        let rgb = (0..w * h * 3).map(|i| (i % 255) as u8).collect();
        encode(&Image { w, h, rgb }, 60, Tags { xmp: None, exif: None }).unwrap()
    }
    fn info() -> Info {
        Info {
            make: "NIKON CORPORATION",
            model: "NIKON Z 8",
            lens: "NIKKOR Z 85mm f/1.2 S",
            time: "2026:06:20 14:03:11".into(),
            sub: "25".into(),
            shutter: (1, 1600),
            fnum: 14,
            iso: 640,
            focal: 85,
            orientation: 8,
        }
    }

    #[test]
    fn every_layout_yields_previews_and_shooting_data() {
        let (m, l) = (flat(480, 320), flat(1200, 800));
        for ext in ["nef", "cr2", "cr3", "arw", "raf", "rw2", "orf", "dng", "pef", "srw"] {
            let f = raw(ext, &info(), &m, &l, (6000, 4000));
            let p = probe(&f.as_slice());
            assert_eq!(p.previews.last().map(|e| (e.w, e.h)), Some((1200, 800)), "{ext}");
            assert_eq!(p.shot.model.as_deref(), Some("Nikon Z 8"), "{ext}");
            assert_eq!(p.shot.lens.as_deref(), Some("NIKKOR Z 85mm f/1.2 S"), "{ext}");
            assert_eq!((p.shot.iso, p.shot.orientation), (Some(640), 8), "{ext}");
            assert_eq!(p.shot.taken.map(|t| t % 60_000), Some(11_250), "{ext}");
            let b = p.best_for(400).unwrap();
            assert!(crate::image::decode_bytes(&f[b.offset as usize..(b.offset + b.len) as usize], None, false).is_ok(), "{ext}");
        }
    }

    #[test]
    fn phone_masks_are_not_taken_for_the_picture() {
        let (m, l) = (flat(480, 320), flat(1200, 800));
        let mut mask: Vec<(u16, Val)> = jpeg_ptr(&flat(1500, 1000)).into();
        mask.extend([(0xfe, Val::Long(vec![0x10004])), (0x106, Val::Short(vec![52527]))]);
        let f = tiff(vec![main_dir(&info()), jpeg_ptr(&m).into(), mask, jpeg_ptr(&l).into()], 42);
        let sizes: Vec<_> = probe(&f.as_slice()).previews.iter().map(|e| e.w).collect();
        assert_eq!(sizes, [480, 1200]);
    }

    #[test]
    fn upright_previews_are_not_rotated_twice() {
        let f = raw("nef", &info(), &flat(320, 480), &flat(800, 1200), (6000, 4000));
        let p = probe(&f.as_slice());
        assert_eq!(p.orientation_for(p.previews.last().unwrap()), 1);
        let f = raw("nef", &info(), &flat(480, 320), &flat(1200, 800), (6000, 4000));
        let p = probe(&f.as_slice());
        assert_eq!(p.orientation_for(p.previews.last().unwrap()), 8);
    }

    #[test]
    fn damaged_files_never_panic() {
        let (m, l) = (flat(160, 120), flat(320, 200));
        let mut seed = 7u32;
        for ext in ["nef", "cr2", "cr3", "raf", "rw2", "orf", "arw"] {
            let f = raw(ext, &info(), &m, &l, (6000, 4000));
            for n in 0..1500 {
                let mut g = f.clone();
                for _ in 0..12 {
                    seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
                    let at = (seed >> 8) as usize % g.len().min(if n % 2 == 0 { 600 } else { usize::MAX });
                    g[at] = seed as u8;
                }
                if n % 3 == 0 {
                    g.truncate(seed as usize % f.len());
                }
                let _ = probe(&g.as_slice());
            }
        }
    }
}
