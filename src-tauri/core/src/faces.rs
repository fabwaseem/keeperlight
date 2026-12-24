// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

//! Finds faces and cuts a close-up of each one out of the full-size picture.
//! It answers "where is a face" and "how far are its eyes open". Nobody is recognised, compared or remembered.
use crate::analysis::measure;
use crate::error::{Error, Result};
use crate::image::{Image, Tags, encode, resize};
use crate::shortlist::{BEHIND, Person};
use rten::{Model, NodeId, RunOptions, ThreadPool};
use rten_tensor::Tensor;
use rten_tensor::prelude::*;
use serde::Serialize;
use std::sync::{Arc, OnceLock};

/// YuNet, MIT licence, see models/yunet.LICENSE. Input 640 by 640 BGR.
static MODEL: &[u8] = include_bytes!("../models/yunet.onnx");
/// Google's MediaPipe face landmarks, Apache 2.0, see models/README.md. Input 256 by 256 RGB, upright.
static POINTS: &[u8] = include_bytes!("../models/face-landmarks.onnx");
const POINT_SIDE: usize = 256;
/// The points model rates how sure it is of a face. Turned or covered faces stay below this.
const CLEAR: f32 = 8.0;
/// Smaller faces have too few pixels for eyelids.
const EYES_FROM: f32 = 48.0;
const SIDE: u32 = 640;
const STRIDES: [u32; 3] = [8, 16, 32];
const SURE: f32 = 0.6;
/// The picture is also searched in overlapping parts at this size, for people far away.
const FAR: u32 = 1600;
const STEP: u32 = 480;
/// More than this is a crowd, not a group portrait.
const MOST: usize = 40;
/// Close-ups are never enlarged, only reduced to this many pixels.
const CLOSE: u32 = 320;

/// Place in the upright picture as shares of its width and height.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Face {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    /// Only comparable between pictures of the same face at about the same size.
    pub sharp: f32,
    /// Opening of the wider eye, height by width. Around 0.3 is open, under 0.165 closed. None when unclear.
    pub eyes: Option<f32>,
}

pub struct Found {
    pub faces: Vec<Face>,
    /// JPEG close-ups in the order of `faces`.
    pub close: Vec<Vec<u8>>,
}
impl Found {
    pub fn bytes(&self) -> usize {
        64 + self.close.iter().map(|c| c.len() + 32).sum::<usize>()
    }
}

thread_local! {
    static OWN: std::cell::RefCell<Option<Arc<ThreadPool>>> = const { std::cell::RefCell::new(None) };
}
/// From now on this thread, and the one that calculates for it, give way to everything the user does.
pub fn quietly() {
    let p = ThreadPool::with_num_threads(1);
    p.run(crate::files::give_way);
    crate::files::give_way();
    OWN.with(|o| *o.borrow_mut() = Some(Arc::new(p)));
}

struct Net {
    model: Model,
    input: NodeId,
    outputs: Vec<NodeId>,
}
impl Net {
    fn load(data: &'static [u8], outputs: &[String]) -> std::result::Result<Net, String> {
        let model = Model::load_static_slice(data).map_err(|e| e.to_string())?;
        let input = *model.input_ids().first().ok_or("no input")?;
        let outputs = outputs.iter().map(|n| model.node_id(n).map_err(|e| e.to_string())).collect::<std::result::Result<_, _>>()?;
        Ok(Net { model, input, outputs })
    }
    fn run(&self, shape: [usize; 4], v: Vec<f32>) -> Result<Vec<Vec<f32>>> {
        // A few threads only: decoding what is on screen matters more.
        static POOL: OnceLock<Arc<ThreadPool>> = OnceLock::new();
        let mut opts = RunOptions::default();
        let own = OWN.with(|o| o.borrow().clone());
        opts.thread_pool = Some(own.unwrap_or_else(|| POOL.get_or_init(|| Arc::new(ThreadPool::with_num_threads(4))).clone()));
        let out = self.model.run(vec![(self.input, Tensor::from_data(&shape, v).into())], &self.outputs, Some(opts)).map_err(failed)?;
        Ok(out.into_iter().map(|v| Tensor::<f32>::try_from(v).map(|t| t.to_vec()).unwrap_or_default()).collect())
    }
}
fn failed(e: impl std::fmt::Display) -> Error {
    Error::invalid(format!("Faces could not be looked for: {e}."))
}
type Loaded = std::result::Result<Net, String>;

fn finder() -> Result<&'static Net> {
    static NET: OnceLock<Loaded> = OnceLock::new();
    let outputs = || STRIDES.iter().flat_map(|s| ["cls", "obj", "bbox", "kps"].map(|n| format!("{n}_{s}"))).collect::<Vec<_>>();
    NET.get_or_init(|| Net::load(MODEL, &outputs())).as_ref().map_err(failed)
}
fn points() -> Result<&'static Net> {
    static NET: OnceLock<Loaded> = OnceLock::new();
    NET.get_or_init(|| Net::load(POINTS, &["Identity".into(), "Identity_1".into()])).as_ref().map_err(failed)
}

#[derive(Clone, Copy, Debug)]
struct Hit {
    score: f32,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    /// Lean of the line through the eyes, in radians.
    lean: f32,
}
impl Hit {
    /// Shared area as a part of the smaller box.
    fn covers(&self, o: &Hit) -> f32 {
        let w = (self.x + self.w).min(o.x + o.w) - self.x.max(o.x);
        let h = (self.y + self.h).min(o.y + o.h) - self.y.max(o.y);
        if w <= 0.0 || h <= 0.0 { 0.0 } else { w * h / (self.w * self.h).min(o.w * o.h).max(1e-6) }
    }
}

/// Looks at one part of at most 640 by 640 pixels. Boxes are in pixels of `img`.
fn look(net: &Net, img: &Image, x0: u32, y0: u32) -> Result<Vec<Hit>> {
    let n = SIDE as usize;
    let mut v = vec![0f32; 3 * n * n];
    for y in 0..SIDE.min(img.h.saturating_sub(y0)) as usize {
        for x in 0..SIDE.min(img.w.saturating_sub(x0)) as usize {
            let i = ((y + y0 as usize) * img.w as usize + x + x0 as usize) * 3;
            for c in 0..3 {
                v[(2 - c) * n * n + y * n + x] = img.rgb[i + c] as f32;
            }
        }
    }
    let out = net.run([1, 3, n, n], v)?;
    let mut hits = vec![];
    for (k, s) in STRIDES.iter().enumerate() {
        let [cls, obj, bbox, kps] = [0, 1, 2, 3].map(|n| &out[k * 4 + n]);
        let cols = (SIDE / s) as usize;
        for i in 0..cls.len().min(obj.len()).min(bbox.len() / 4).min(kps.len() / 10) {
            let score = (cls[i].clamp(0.0, 1.0) * obj[i].clamp(0.0, 1.0)).sqrt();
            if score < SURE {
                continue;
            }
            let (s, b) = (*s as f32, &bbox[i * 4..i * 4 + 4]);
            let (w, h) = (b[2].min(6.0).exp() * s, b[3].min(6.0).exp() * s);
            let (cx, cy) = (((i % cols) as f32 + b[0]) * s, ((i / cols) as f32 + b[1]) * s);
            let e = &kps[i * 10..i * 10 + 4];
            let lean = (e[3] - e[1]).atan2(e[2] - e[0]);
            hits.push(Hit { score, lean, x: x0 as f32 + cx - w / 2.0, y: y0 as f32 + cy - h / 2.0, w, h });
        }
    }
    Ok(hits)
}

/// Starts of overlapping parts that together cover `len`.
fn starts(len: u32) -> Vec<u32> {
    let last = len.saturating_sub(SIDE);
    let mut v: Vec<u32> = (0..last).step_by(STEP as usize).collect();
    v.push(last);
    v
}

/// Best first, without doubles. Boxes are shares of the picture. `small` also looks at parts one by one, which
/// finds faces far away and takes about seven times as long.
fn detect(img: &Image, small: bool) -> Result<Vec<Hit>> {
    let net = finder()?;
    let mut all = vec![];
    let near = resize(img, SIDE);
    let share = |h: Hit, i: &Image| Hit { x: h.x / i.w as f32, y: h.y / i.h as f32, w: h.w / i.w as f32, h: h.h / i.h as f32, ..h };
    all.extend(look(net, &near, 0, 0)?.into_iter().map(|h| share(h, &near)));
    if small && img.edge() > SIDE * 5 / 4 {
        let far = resize(img, FAR);
        for y in starts(far.h) {
            for x in starts(far.w) {
                all.extend(
                    look(net, &far, x, y)?
                        .into_iter()
                        // A face cut by the edge of a part is whole in the next one or in the full view.
                        .filter(|h| {
                            (x == 0 || h.x > x as f32 + 1.0)
                                && (y == 0 || h.y > y as f32 + 1.0)
                                && (x + SIDE >= far.w || h.x + h.w < (x + SIDE) as f32 - 1.0)
                                && (y + SIDE >= far.h || h.y + h.h < (y + SIDE) as f32 - 1.0)
                        })
                        .map(|h| share(h, &far)),
                );
            }
        }
    }
    all.sort_by(|a, b| b.score.total_cmp(&a.score));
    let mut kept: Vec<Hit> = vec![];
    for h in all {
        if kept.iter().all(|k| k.covers(&h) < 0.4) {
            kept.push(h);
        }
    }
    Ok(kept)
}

fn cut(img: &Image, x: f32, y: f32, w: f32, h: f32) -> Image {
    let at = |v: f32, max: u32| (v.max(0.0) as u32).min(max.saturating_sub(1));
    let (x0, y0) = (at(x, img.w), at(y, img.h));
    let (x1, y1) = ((x + w).clamp(x0 as f32 + 1.0, img.w as f32) as u32, (y + h).clamp(y0 as f32 + 1.0, img.h as f32) as u32);
    let mut rgb = Vec::with_capacity(((x1 - x0) * (y1 - y0) * 3) as usize);
    for r in y0..y1 {
        let a = (r as usize * img.w as usize + x0 as usize) * 3;
        rgb.extend_from_slice(&img.rgb[a..a + (x1 - x0) as usize * 3]);
    }
    Image { w: x1 - x0, h: y1 - y0, rgb }
}

/// How far the eyes are open, or None when the face is too small, turned or covered to tell.
fn eyes(img: &Image, h: &Hit) -> Result<Option<f32>> {
    let (w, ht) = (h.w * img.w as f32, h.h * img.h as f32);
    if w.min(ht) < EYES_FROM {
        return Ok(None);
    }
    let (cx, cy) = (h.x * img.w as f32 + w / 2.0, h.y * img.h as f32 + ht / 2.0);
    let n = POINT_SIDE;
    let (c, s) = (h.lean.cos() * w.max(ht) * 1.5 / n as f32, h.lean.sin() * w.max(ht) * 1.5 / n as f32);
    let at = |x: i64, y: i64, k: usize| {
        if x < 0 || y < 0 || x >= img.w as i64 || y >= img.h as i64 { 0.0 } else { img.rgb[(y as usize * img.w as usize + x as usize) * 3 + k] as f32 }
    };
    let mut v = Vec::with_capacity(n * n * 3);
    for r in 0..n {
        for q in 0..n {
            let (u, t) = (q as f32 - n as f32 / 2.0, r as f32 - n as f32 / 2.0);
            let (x, y) = (cx + u * c - t * s, cy + u * s + t * c);
            let (x0, y0) = (x.floor(), y.floor());
            let (fx, fy) = (x - x0, y - y0);
            let (x0, y0) = (x0 as i64, y0 as i64);
            for k in 0..3 {
                let top = at(x0, y0, k) * (1.0 - fx) + at(x0 + 1, y0, k) * fx;
                let low = at(x0, y0 + 1, k) * (1.0 - fx) + at(x0 + 1, y0 + 1, k) * fx;
                v.push((top * (1.0 - fy) + low * fy) / 255.0);
            }
        }
    }
    let out = points()?.run([1, n, n, 3], v)?;
    let (p, sure) = (&out[0], out[1].first().copied().unwrap_or(0.0));
    if sure < CLEAR || p.len() < 478 * 3 {
        return Ok(None);
    }
    let d = |a: usize, b: usize| (p[a * 3] - p[b * 3]).hypot(p[a * 3 + 1] - p[b * 3 + 1]);
    // Corner, two upper lid points, corner, two lower lid points of each eye.
    let open = |[a, b, c, e, f, g]: [usize; 6]| (d(b, g) + d(c, f)) / (2.0 * d(a, e)).max(1e-3);
    let wide = open([33, 160, 158, 133, 153, 144]).max(open([362, 385, 387, 263, 373, 380]));
    Ok(wide.is_finite().then_some(wide))
}

fn hits(img: &Image, small: bool) -> Result<Vec<Hit>> {
    let mut h = detect(img, small)?;
    h.sort_by(|a, b| (b.w * b.h).total_cmp(&(a.w * a.h)));
    h.truncate(MOST);
    Ok(h)
}
fn sharp(img: &Image, h: &Hit) -> f32 {
    let (w, t) = (img.w as f32, img.h as f32);
    measure(&resize(&cut(img, h.x * w, h.y * t, h.w * w, h.h * t), CLOSE)).sharp
}

/// Only what the shortlist needs, from a reduced picture. Faces too small to judge are not looked for, and
/// people far behind the main ones are not measured, since they decide nothing.
pub fn glance(img: &Image) -> Result<Vec<Person>> {
    let v = hits(img, false)?;
    let top = v.first().map_or(0.0, |h| h.w * h.h);
    v.iter()
        .filter(|h| h.w * h.h >= top * BEHIND)
        .map(|h| Ok(Person { area: h.w * h.h, sharp: sharp(img, h), eyes: eyes(img, h)? }))
        .collect()
}

/// Largest face first: the people the picture is about.
pub fn find(full: &Image) -> Result<Found> {
    let mut f = Found { faces: vec![], close: vec![] };
    for hit in hits(full, true)? {
        let (x, y, w, h) = (hit.x * full.w as f32, hit.y * full.h as f32, hit.w * full.w as f32, hit.h * full.h as f32);
        // Square with room for hair and chin; at the edge of the picture it moves inwards.
        let side = (w.max(h) * 1.5).min(full.w.min(full.h) as f32);
        let left = (x + w / 2.0 - side / 2.0).clamp(0.0, full.w as f32 - side);
        let top = (y + h / 2.0 - side / 2.0).clamp(0.0, full.h as f32 - side);
        let close = resize(&cut(full, left, top, side, side), CLOSE);
        f.close.push(encode(&close, 86, Tags { xmp: None, exif: None }).map_err(Error::invalid)?);
        f.faces.push(Face { x: hit.x, y: hit.y, w: hit.w, h: hit.h, sharp: sharp(full, &hit), eyes: eyes(full, &hit)? });
    }
    Ok(f)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parts_cover_the_whole_length() {
        assert_eq!(starts(400), [0]);
        assert_eq!(starts(640), [0]);
        for len in [641, 1067, 1600, 2000] {
            let s = starts(len);
            assert_eq!(s.last().unwrap() + SIDE, len);
            assert!(s.windows(2).all(|w| w[1] > w[0] && w[1] - w[0] <= STEP), "{s:?}");
        }
    }

    #[test]
    fn nothing_is_found_in_an_empty_picture_of_any_shape() {
        for (w, h) in [(1, 1), (30, 900), (2400, 60), (1800, 1200)] {
            let f = find(&Image { w, h, rgb: vec![120; (w * h * 3) as usize] }).unwrap();
            assert!(f.faces.is_empty() && f.close.is_empty());
        }
    }

    #[test]
    fn the_sample_portrait_shows_who_blinks() {
        // Left to right in the pictures; the fourth frame is the good one.
        let shut = [(4125, vec![0]), (4126, vec![3]), (4128, vec![]), (4129, vec![1, 4])];
        for (n, want) in shut {
            let b = std::fs::read(format!("{}/../samples/SAMPLE_{n}.jpg", env!("CARGO_MANIFEST_DIR"))).unwrap();
            let img = crate::image::decode_bytes(&b, None, false).unwrap();
            let mut f = find(&img).unwrap().faces;
            f.sort_by(|a, b| (a.x + a.w / 2.0).total_cmp(&(b.x + b.w / 2.0)));
            assert_eq!(f.len(), 5, "{n}");
            let got: Vec<usize> = f.iter().enumerate().filter(|(_, f)| f.eyes.is_some_and(|e| e < crate::shortlist::SHUT)).map(|x| x.0).collect();
            assert_eq!(got, want, "{n}: {:?}", f.iter().map(|f| f.eyes).collect::<Vec<_>>());
            let g = glance(&resize(&img, 1600)).unwrap();
            assert_eq!(g.iter().filter(|p| p.eyes.is_some_and(|e| e < crate::shortlist::SHUT)).count(), want.len(), "{n} at a glance");
        }
    }

    #[test]
    fn a_close_up_stays_inside_the_picture() {
        let i = Image { w: 40, h: 30, rgb: vec![9; 40 * 30 * 3] };
        for (x, y, w, h) in [(-5.0, -5.0, 20.0, 20.0), (35.0, 25.0, 50.0, 50.0), (99.0, 99.0, 1.0, 1.0)] {
            let c = cut(&i, x, y, w, h);
            assert_eq!(c.rgb.len(), (c.w * c.h * 3) as usize);
            assert!(c.w >= 1 && c.h >= 1 && c.w <= 40 && c.h <= 30);
        }
    }
}
