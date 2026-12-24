// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

//! Perceptual hash, sharpness and histogram.
use crate::image::{Image, resize};
use serde::Serialize;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Metrics {
    pub hash: u64,
    pub sharp: f32,
}

fn luma(p: &[u8]) -> f32 {
    0.2126 * p[0] as f32 + 0.7152 * p[1] as f32 + 0.0722 * p[2] as f32
}

fn luma_plane(img: &Image) -> Vec<f32> {
    img.rgb.as_chunks::<3>().0.iter().map(|p| luma(p)).collect()
}

/// Area-averaged brightness on a small grid.
fn grid(l: &[f32], w: usize, h: usize, gw: usize, gh: usize) -> Vec<f32> {
    (0..gh * gw)
        .map(|i| {
            let (gx, gy) = (i % gw, i / gw);
            let (x0, x1) = (gx * w / gw, ((gx + 1) * w / gw).max(gx * w / gw + 1).min(w));
            let (y0, y1) = (gy * h / gh, ((gy + 1) * h / gh).max(gy * h / gh + 1).min(h));
            let mut s = 0.0;
            for y in y0..y1 {
                s += l[y * w + x0..y * w + x1].iter().sum::<f32>();
            }
            s / ((x1 - x0) * (y1 - y0)).max(1) as f32
        })
        .collect()
}

/// `img` should be about 1000 px so scores compare across frames of one camera.
pub fn measure(img: &Image) -> Metrics {
    let (w, h) = (img.w as usize, img.h as usize);
    let l = luma_plane(img);
    if w < 16 || h < 16 {
        return Metrics { hash: 0, sharp: 0.0 };
    }
    // 32 horizontal + 32 vertical gradients: survives exposure changes, notices reframing.
    let (a, b) = (grid(&l, w, h, 9, 4), grid(&l, w, h, 8, 5));
    let mut hash = 0u64;
    for y in 0..4 {
        for x in 0..8 {
            hash = hash << 1 | (a[y * 9 + x] > a[y * 9 + x + 1]) as u64;
        }
    }
    for y in 0..4 {
        for x in 0..8 {
            hash = hash << 1 | (b[y * 8 + x] > b[(y + 1) * 8 + x]) as u64;
        }
    }
    Metrics { hash, sharp: sharpness(&l, w, h) }
}

/// Mean detail of the sharpest 4% of tiles, so a crisp subject on a blurred
/// background scores well. Only meaningful between similar frames.
fn sharpness(l: &[f32], w: usize, h: usize) -> f32 {
    const T: usize = 24;
    let mut tiles = vec![];
    for ty in 0..(h - 2) / T {
        for tx in 0..(w - 2) / T {
            let mut s = 0.0;
            for y in ty * T + 1..ty * T + T + 1 {
                for x in tx * T + 1..tx * T + T + 1 {
                    let i = y * w + x;
                    let v = 4.0 * l[i] - l[i - 1] - l[i + 1] - l[i - w] - l[i + w];
                    s += v * v;
                }
            }
            tiles.push(s / (T * T) as f32);
        }
    }
    if tiles.is_empty() {
        return 0.0;
    }
    tiles.sort_by(|a, b| b.total_cmp(a));
    let n = (tiles.len() / 25).max(1);
    (tiles[..n].iter().sum::<f32>() / n as f32).sqrt()
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Histogram {
    pub r: Vec<u32>,
    pub g: Vec<u32>,
    pub b: Vec<u32>,
    /// Share of pixels with a channel at the limit, 0 to 1.
    pub shadows: f32,
    pub highlights: f32,
}

pub fn histogram(img: &Image) -> Histogram {
    let mut c = [vec![0u32; 256], vec![0u32; 256], vec![0u32; 256]];
    let (mut lo, mut hi, mut n) = (0u32, 0u32, 0u32);
    let small;
    let img = if img.edge() > 1600 {
        small = resize(img, 1600);
        &small
    } else {
        img
    };
    for p in img.rgb.as_chunks::<3>().0 {
        for k in 0..3 {
            c[k][p[k] as usize] += 1;
        }
        n += 1;
        lo += (p[0].max(p[1]).max(p[2]) <= 2) as u32;
        hi += (p[0].max(p[1]).max(p[2]) >= 253) as u32;
    }
    let [r, g, b] = c;
    Histogram { r, g, b, shadows: lo as f32 / n.max(1) as f32, highlights: hi as f32 / n.max(1) as f32 }
}

/// One frame as the grouper sees it.
#[derive(Clone, Copy, Debug)]
pub struct Item {
    pub id: u32,
    pub taken: Option<i64>,
    /// Same number means same camera body.
    pub camera: u32,
    pub hash: Option<u64>,
}

#[derive(Clone, Copy, Debug)]
pub struct GroupRule {
    /// Frames this close in time are a burst when they also look alike.
    pub burst_ms: i64,
    /// Frames this close are grouped only when nearly identical.
    pub similar_ms: i64,
    /// Bits of 64 that may differ. The near-duplicate limit is half of it.
    pub distance: u32,
}

impl Default for GroupRule {
    fn default() -> Self {
        GroupRule { burst_ms: 1500, similar_ms: 60_000, distance: 16 }
    }
}

/// Groups of two or more, each in time order. Frames without a time or hash stay single.
pub fn group(items: &[Item], rule: GroupRule) -> Vec<Vec<u32>> {
    let mut v: Vec<(i64, u32, u32, u64)> =
        items.iter().filter_map(|i| Some((i.taken?, i.camera, i.id, i.hash?))).collect();
    v.sort_by_key(|x| (x.1, x.0, x.2));
    let (mut out, mut cur): (Vec<Vec<u32>>, Vec<u32>) = (vec![], vec![]);
    let mut prev: Option<(i64, u32, u32, u64)> = None;
    for x in v {
        let joined = prev.is_some_and(|p| {
            let (gap, d) = (x.0 - p.0, (x.3 ^ p.3).count_ones());
            p.1 == x.1 && ((gap <= rule.burst_ms && d <= rule.distance) || (gap <= rule.similar_ms && d <= rule.distance / 2))
        });
        if !joined {
            if cur.len() > 1 {
                out.push(std::mem::take(&mut cur));
            }
            cur.clear();
        }
        cur.push(x.2);
        prev = Some(x);
    }
    if cur.len() > 1 {
        out.push(cur);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scene(shift: usize, blur: usize, gain: f32) -> Image {
        let (w, h) = (600usize, 400usize);
        let base = |x: usize, y: usize| {
            let v = if (x / 8 + y / 8).is_multiple_of(2) { 40.0 } else { 0.0 };
            60.0 + v + 80.0 * ((x as f32 / 90.0).sin() * (y as f32 / 70.0).cos())
        };
        let mut rgb = vec![];
        for y in 0..h {
            for x in 0..w {
                let mut s = 0.0;
                for d in 0..=blur {
                    s += base(x + shift + d, y);
                }
                rgb.extend([(s / (blur + 1) as f32 * gain).clamp(0.0, 255.0) as u8; 3]);
            }
        }
        Image { w: w as u32, h: h as u32, rgb }
    }
    fn it(id: u32, taken: i64, hash: u64) -> Item {
        Item { id, taken: Some(taken), camera: 0, hash: Some(hash) }
    }

    #[test]
    fn sharper_frame_scores_higher() {
        let (a, b) = (measure(&scene(0, 0, 1.0)), measure(&scene(0, 9, 1.0)));
        assert!(a.sharp > b.sharp * 1.5, "{a:?} {b:?}");
    }

    #[test]
    fn hash_ignores_exposure_and_small_shift() {
        let a = measure(&scene(0, 0, 1.0)).hash;
        assert!((a ^ measure(&scene(3, 0, 0.8)).hash).count_ones() <= 8);
        assert!((a ^ measure(&scene(160, 0, 1.0)).hash).count_ones() > 16);
    }

    #[test]
    fn groups_by_time_and_likeness() {
        let r = GroupRule::default();
        let g = group(&[it(1, 0, 0), it(2, 200, 1), it(3, 400, 3), it(4, 5_000, !0), it(5, 5_100, 0)], r);
        assert_eq!(g, vec![vec![1, 2, 3]]);
        // 20 s apart: only near-identical frames join.
        assert_eq!(group(&[it(1, 0, 0), it(2, 20_000, 0xff)], r).len(), 1);
        assert_eq!(group(&[it(1, 0, 0), it(2, 20_000, 0xfff)], r).len(), 0);
        assert_eq!(group(&[it(1, 0, 0), it(2, 90_000, 0)], r).len(), 0);
    }

    #[test]
    fn cameras_do_not_mix_and_missing_data_is_left_alone() {
        let mut b = it(2, 100, 0);
        b.camera = 1;
        assert!(group(&[it(1, 0, 0), b], GroupRule::default()).is_empty());
        let mut c = it(3, 100, 0);
        c.hash = None;
        let mut d = it(4, 100, 0);
        d.taken = None;
        assert!(group(&[it(1, 0, 0), c, d], GroupRule::default()).is_empty());
    }
}
