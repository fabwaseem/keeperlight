// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

//! JPEG decode, colour conversion to sRGB, orientation and resizing on RGB8 buffers.
use crate::error::{Error, Result};
use crate::probe::Embedded;
use crate::source::{FileSource, Source};
use fast_image_resize as fir;
use std::path::Path;
use zune_core::{bytestream::ZCursor, colorspace::ColorSpace, options::DecoderOptions};
use zune_jpeg::{JpegDecoder, JpegScale};

#[derive(Clone, Debug, PartialEq)]
pub struct Image {
    pub w: u32,
    pub h: u32,
    pub rgb: Vec<u8>,
}

impl Image {
    pub fn edge(&self) -> u32 {
        self.w.max(self.h)
    }
}

/// Decodes `e`, shrinking inside the JPEG transform when only `edge` pixels are wanted.
pub fn decode(path: &Path, e: Embedded, edge: Option<u32>, adobe_rgb: bool) -> Result<Image> {
    let src = FileSource::open(path).map_err(|x| Error::io("Reading", path, x))?;
    let bytes = src.read_upto(e.offset, e.len as usize).map_err(|x| Error::io("Reading", path, x))?;
    decode_bytes(&bytes, edge, adobe_rgb).map_err(|r| Error::image(path, r))
}

pub fn decode_bytes(bytes: &[u8], edge: Option<u32>, adobe_rgb: bool) -> std::result::Result<Image, String> {
    let opts = DecoderOptions::default()
        .set_max_width(65_535)
        .set_max_height(65_535)
        .set_strict_mode(false)
        .jpeg_set_out_colorspace(ColorSpace::RGB);
    let mut d = JpegDecoder::new_with_options(ZCursor::new(bytes), opts);
    d.decode_headers().map_err(|e| e.to_string())?;
    let (w, h) = d.info().map(|i| (i.width as u32, i.height as u32)).ok_or("no image header")?;
    if w as u64 * h as u64 > 400_000_000 {
        return Err("the picture is larger than 400 megapixels".into());
    }
    let icc = d.icc_profile();
    let scale = edge.and_then(|want| {
        let long = w.max(h);
        // Half size is left out: the full decoder is vectorised and beats it.
        [(JpegScale::Eighth, 8), (JpegScale::Quarter, 4)]
            .into_iter()
            .find(|(_, n)| long / n >= want)
            .map(|(s, _)| s)
    });
    let (rgb, w, h) = match scale.and_then(|s| Some((s, d.scaled_dimensions(s)?, d.scaled_output_buffer_size(s)?))) {
        Some((s, (sw, sh), n)) => {
            let mut out = vec![0; n];
            d.decode_scaled_into(s, &mut out).map_err(|e| e.to_string())?;
            (out, sw as u32, sh as u32)
        }
        None => (d.decode().map_err(|e| e.to_string())?, w, h),
    };
    if rgb.len() != w as usize * h as usize * 3 {
        return Err("unexpected colour layout".into());
    }
    let mut img = Image { w, h, rgb };
    let profile = match icc {
        Some(p) => Profile::parse(&p),
        None if adobe_rgb => Some(Profile::adobe_rgb()),
        None => None,
    };
    if let Some(p) = profile {
        p.to_srgb(&mut img.rgb);
    }
    Ok(img)
}

pub fn resize(img: &Image, edge: u32) -> Image {
    if img.edge() <= edge || edge == 0 {
        return img.clone();
    }
    let k = edge as f64 / img.edge() as f64;
    let (w, h) = (((img.w as f64 * k).round() as u32).max(1), ((img.h as f64 * k).round() as u32).max(1));
    let mut out = fir::images::Image::new(w, h, fir::PixelType::U8x3);
    let opts = fir::ResizeOptions::new().resize_alg(fir::ResizeAlg::Convolution(fir::FilterType::Hamming));
    let done = fir::images::ImageRef::new(img.w, img.h, &img.rgb, fir::PixelType::U8x3)
        .ok()
        .and_then(|s| fir::Resizer::new().resize(&s, &mut out, &opts).ok());
    if done.is_none() {
        return img.clone();
    }
    Image { w, h, rgb: out.into_vec() }
}

/// Gives `img` the brightness and colour balance of `look`, another rendering of the same scene.
/// Each channel gets one rising curve, so detail stays where it is.
pub fn match_tones(img: &mut Image, look: &Image) {
    let small = resize(img, 448);
    let look = resize(look, 448);
    let share = |i: &Image, c: usize| {
        let mut h = [0f32; 256];
        i.rgb.iter().skip(c).step_by(3).for_each(|&v| h[v as usize] += 1.0);
        let all = h.iter().sum::<f32>().max(1.0);
        let mut sum = 0.0;
        h.map(|n| {
            sum += n / all;
            sum
        })
    };
    let curves: [[u8; 256]; 3] = std::array::from_fn(|c| {
        let (from, to) = (share(&small, c), share(&look, c));
        let mut raw = [0f32; 256];
        for v in 0..256 {
            // The middle of this value's share, so flat areas do not jump to the next step.
            let at = (from[v] + if v > 0 { from[v - 1] } else { 0.0 }) / 2.0;
            let i = to.partition_point(|s| *s < at).min(255);
            let low = if i > 0 { to[i - 1] } else { 0.0 };
            raw[v] = i as f32 - 0.5 + ((at - low) / (to[i] - low).max(1e-6)).clamp(0.0, 1.0);
        }
        // Smoothing keeps skies free of steps and the curve rising.
        std::array::from_fn(|v| {
            let (a, b) = (v.saturating_sub(4), (v + 4).min(255));
            (raw[a..=b].iter().sum::<f32>() / (b - a + 1) as f32).round().clamp(0.0, 255.0) as u8
        })
    });
    for p in img.rgb.as_chunks_mut::<3>().0 {
        for c in 0..3 {
            p[c] = curves[c][p[c] as usize];
        }
    }
}

/// Applies an EXIF orientation (1 to 8) so the picture is upright.
pub fn orient(img: Image, o: u8) -> Image {
    if !(2..=8).contains(&o) {
        return img;
    }
    let (w, h) = (img.w as usize, img.h as usize);
    let (nw, nh) = if o >= 5 { (h, w) } else { (w, h) };
    let mut out = vec![0u8; img.rgb.len()];
    // Position and step in the source for each destination row.
    for (y, row) in out.chunks_exact_mut(nw * 3).enumerate() {
        let (start, step): (isize, isize) = match o {
            2 => ((y * w + w - 1) as isize, -1),
            3 => (((h - 1 - y) * w + w - 1) as isize, -1),
            4 => (((h - 1 - y) * w) as isize, 1),
            5 => (y as isize, w as isize),
            6 => (((h - 1) * w + y) as isize, -(w as isize)),
            7 => (((h - 1) * w + w - 1 - y) as isize, -(w as isize)),
            _ => ((w - 1 - y) as isize, w as isize),
        };
        let mut s = start;
        for px in row.as_chunks_mut::<3>().0 {
            let i = s as usize * 3;
            px.copy_from_slice(&img.rgb[i..i + 3]);
            s += step;
        }
    }
    Image { w: nw as u32, h: nh as u32, rgb: out }
}

/// Copies one square of the picture; clipped at the right and bottom edges.
pub fn crop(img: &Image, x: u32, y: u32, size: u32) -> Option<Image> {
    if x >= img.w || y >= img.h {
        return None;
    }
    let (w, h) = (size.min(img.w - x), size.min(img.h - y));
    let mut rgb = Vec::with_capacity(w as usize * h as usize * 3);
    for r in y..y + h {
        let a = (r as usize * img.w as usize + x as usize) * 3;
        rgb.extend_from_slice(&img.rgb[a..a + w as usize * 3]);
    }
    Some(Image { w, h, rgb })
}

pub struct Tags<'a> {
    pub xmp: Option<&'a str>,
    pub exif: Option<Vec<u8>>,
}

pub fn encode(img: &Image, quality: u8, tags: Tags) -> std::result::Result<Vec<u8>, String> {
    let (w, h) = (u16::try_from(img.w), u16::try_from(img.h));
    let (Ok(w), Ok(h)) = (w, h) else { return Err("too large for JPEG".into()) };
    let mut out = Vec::with_capacity(img.rgb.len() / 6);
    let mut enc = jpeg_encoder::Encoder::new(&mut out, quality);
    if quality >= 90 {
        enc.set_sampling_factor(jpeg_encoder::SamplingFactor::F_1_1);
    }
    if let Some(x) = tags.exif {
        let mut seg = b"Exif\0\0".to_vec();
        seg.extend(x);
        enc.add_app_segment(1, seg).map_err(|e| e.to_string())?;
    }
    if let Some(x) = tags.xmp.filter(|x| x.len() < 65_000) {
        let mut seg = b"http://ns.adobe.com/xap/1.0/\0".to_vec();
        seg.extend_from_slice(x.as_bytes());
        enc.add_app_segment(1, seg).map_err(|e| e.to_string())?;
    }
    enc.encode(&img.rgb, w, h, jpeg_encoder::ColorType::Rgb).map_err(|e| e.to_string())?;
    Ok(out)
}

/* ---------- Colour ---------- */

type M3 = [[f32; 3]; 3];

/// Matrix profile: three primaries plus one tone curve per channel, relative to D50.
pub struct Profile {
    m: M3,
    curves: [Vec<f32>; 3],
}

/// XYZ (D50) to linear sRGB.
const TO_SRGB: M3 =
    [[3.134_136, -1.617_386, -0.490_662], [-0.978_795, 1.916_254, 0.033_443], [0.071_955, -0.228_977, 1.405_386]];

fn curve(f: impl Fn(f32) -> f32) -> Vec<f32> {
    (0..256).map(|i| f(i as f32 / 255.0)).collect()
}

fn srgb_encode(v: f32) -> f32 {
    if v <= 0.003_130_8 { v * 12.92 } else { 1.055 * v.powf(1.0 / 2.4) - 0.055 }
}

impl Profile {
    pub fn adobe_rgb() -> Self {
        let c = curve(|v| v.powf(563.0 / 256.0));
        Profile {
            m: [[0.609_74, 0.205_28, 0.149_19], [0.311_11, 0.625_67, 0.063_22], [0.019_47, 0.060_87, 0.744_57]],
            curves: [c.clone(), c.clone(), c],
        }
    }
    /// `None` for anything that is not a plain RGB matrix profile; pixels then stay as they are.
    pub fn parse(b: &[u8]) -> Option<Self> {
        let be = |o: usize| b.get(o..o + 4).map(|v| u32::from_be_bytes([v[0], v[1], v[2], v[3]]));
        let fixed = |o: usize| be(o).map(|v| v as i32 as f32 / 65536.0);
        if b.get(16..20)? != b"RGB " {
            return None;
        }
        let tag = |name: &[u8; 4]| {
            (0..be(128)?.min(100) as usize)
                .map(|i| 132 + i * 12)
                .find(|&o| b.get(o..o + 4) == Some(name))
                .and_then(|o| be(o + 4))
                .map(|o| o as usize)
        };
        let mut m = [[0.0; 3]; 3];
        for (c, n) in [b"rXYZ", b"gXYZ", b"bXYZ"].into_iter().enumerate() {
            let o = tag(n)?;
            for (r, row) in m.iter_mut().enumerate() {
                row[c] = fixed(o + 8 + r * 4)?;
            }
        }
        let trc = |n: &[u8; 4]| -> Option<Vec<f32>> {
            let o = tag(n)?;
            match b.get(o..o + 4)? {
                b"curv" => {
                    let n = be(o + 8)? as usize;
                    let at = |i: usize| b.get(o + 12 + i * 2..o + 14 + i * 2).map(|v| u16::from_be_bytes([v[0], v[1]]) as f32);
                    match n {
                        0 => Some(curve(|v| v)),
                        1 => at(0).map(|g| curve(|v| v.powf(g / 256.0))),
                        _ => {
                            let t: Option<Vec<f32>> = (0..n.min(65536)).map(|i| at(i).map(|v| v / 65535.0)).collect();
                            let t = t?;
                            Some(curve(|v| {
                                let p = v * (t.len() - 1) as f32;
                                let i = (p as usize).min(t.len() - 2);
                                t[i] + (t[i + 1] - t[i]) * (p - i as f32)
                            }))
                        }
                    }
                }
                b"para" => {
                    let kind = u16::from_be_bytes([*b.get(o + 8)?, *b.get(o + 9)?]);
                    let p: Vec<f32> = (0..7).map_while(|i| fixed(o + 12 + i * 4)).collect();
                    let g = *p.first()?;
                    match kind {
                        0 => Some(curve(|v| v.powf(g))),
                        3 if p.len() >= 5 => {
                            Some(curve(|v| if v >= p[4] { (p[1] * v + p[2]).max(0.0).powf(g) } else { p[3] * v }))
                        }
                        _ => None,
                    }
                }
                _ => None,
            }
        };
        Some(Profile { m, curves: [trc(b"rTRC")?, trc(b"gTRC")?, trc(b"bTRC")?] })
    }

    pub fn to_srgb(&self, rgb: &mut [u8]) {
        let mut m = [[0.0f32; 3]; 3];
        for (r, row) in m.iter_mut().enumerate() {
            for (c, v) in row.iter_mut().enumerate() {
                *v = (0..3).map(|k| TO_SRGB[r][k] * self.m[k][c]).sum();
            }
        }
        let identity = (0..3).all(|r| (0..3).all(|c| (m[r][c] - if r == c { 1.0 } else { 0.0 }).abs() < 0.01));
        if identity && (self.curves[0][128] - 0.2158).abs() < 0.01 {
            return;
        }
        let enc: Vec<u8> = (0..=4096).map(|i| (srgb_encode(i as f32 / 4096.0) * 255.0 + 0.5) as u8).collect();
        for px in rgb.as_chunks_mut::<3>().0 {
            let l = [self.curves[0][px[0] as usize], self.curves[1][px[1] as usize], self.curves[2][px[2] as usize]];
            for (r, p) in px.iter_mut().enumerate() {
                let v = m[r][0] * l[0] + m[r][1] * l[1] + m[r][2] * l[2];
                *p = enc[(v.clamp(0.0, 1.0) * 4096.0) as usize];
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn numbered(w: u32, h: u32) -> Image {
        Image { w, h, rgb: (0..w * h).flat_map(|i| [i as u8; 3]).collect() }
    }
    fn first(i: &Image) -> Vec<u8> {
        i.rgb.chunks(3).map(|p| p[0]).collect()
    }

    #[test]
    fn tones_follow_the_camera_without_reordering() {
        let ramp = |f: &dyn Fn(f32) -> f32| Image {
            w: 256,
            h: 8,
            rgb: (0..256 * 8).flat_map(|i| [(f((i % 256) as f32 / 255.0) * 255.0).round() as u8; 3]).collect(),
        };
        let mut dark = ramp(&|x| x * x);
        let look = ramp(&|x| x);
        match_tones(&mut dark, &look);
        let row: Vec<_> = dark.rgb[..768].iter().step_by(3).copied().collect();
        assert!(row.windows(2).all(|w| w[0] <= w[1]), "brighter stays brighter");
        for x in [64, 128, 192, 240] {
            assert!((row[x] as i32 - x as i32).abs() <= 8, "{x} became {}", row[x]);
        }
    }

    #[test]
    fn all_orientations_match_exif_definitions() {
        // 0 1 2
        // 3 4 5
        let want: [(u8, &[u8]); 8] = [
            (1, &[0, 1, 2, 3, 4, 5]),
            (2, &[2, 1, 0, 5, 4, 3]),
            (3, &[5, 4, 3, 2, 1, 0]),
            (4, &[3, 4, 5, 0, 1, 2]),
            (5, &[0, 3, 1, 4, 2, 5]),
            (6, &[3, 0, 4, 1, 5, 2]),
            (7, &[5, 2, 4, 1, 3, 0]),
            (8, &[2, 5, 1, 4, 0, 3]),
        ];
        for (o, px) in want {
            let r = orient(numbered(3, 2), o);
            assert_eq!(first(&r), px, "orientation {o}");
            assert_eq!((r.w, r.h), if o >= 5 { (2, 3) } else { (3, 2) });
        }
    }

    #[test]
    fn adobe_rgb_keeps_neutrals_and_widens_green() {
        let mut px = vec![128, 128, 128, 255, 255, 255, 100, 180, 100];
        Profile::adobe_rgb().to_srgb(&mut px);
        assert!(px[..3].iter().all(|v| (*v as i32 - 128).abs() <= 2), "{px:?}");
        assert!(px[3..6].iter().all(|v| *v >= 253), "{px:?}");
        assert!(px[6] < 90 && px[7] >= 180, "{px:?}");
    }

    #[test]
    fn crop_clips_at_edges() {
        let c = crop(&numbered(5, 4), 3, 2, 4).unwrap();
        assert_eq!((c.w, c.h, first(&c)), (2, 2, vec![13, 14, 18, 19]));
        assert!(crop(&numbered(5, 4), 5, 0, 4).is_none());
    }

    #[test]
    fn truncated_and_garbage_jpegs_do_not_panic() {
        let img = Image { w: 320, h: 200, rgb: (0..320 * 200 * 3).map(|i| (i % 251) as u8).collect() };
        let j = encode(&img, 85, Tags { xmp: None, exif: None }).unwrap();
        assert!(decode_bytes(&j, None, false).is_ok());
        for n in (0..j.len()).step_by(j.len() / 40) {
            let _ = decode_bytes(&j[..n], Some(100), false);
        }
        assert!(decode_bytes(b"not a jpeg", None, false).is_err());
    }
}
