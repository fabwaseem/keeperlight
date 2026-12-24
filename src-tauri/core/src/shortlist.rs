// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

//! Proposes a balanced selection for a whole day. It only proposes: nothing here changes a mark.
//!
//! A day is split into moments, a moment into scenes (a burst or a single frame). Every moment gets its
//! share of the wanted number, every scene is represented by its best frame, and scenes that look or
//! happen apart go before near-repeats. The photographer's own picks are always in, rejects always out.
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

/// A pause longer than this starts a new moment. The same number is used by the web side.
pub const PAUSE: i64 = 30_000;
/// Nothing for this long is worth telling.
const QUIET: i64 = 15 * 60_000;
/// Fewer missing numbers than this are usually shots deleted in the camera.
const HOLE: u32 = 20;
/// Eye opening (height by width). Below it an eye reads as closed.
pub const SHUT: f32 = 0.165;
/// From here an eye is surely open. Between the two lie smiles, half blinks and doubt.
const OPEN: f32 = 0.22;

/// 0 is closed, 1 is open. A face that cannot be read is neither.
fn openness(p: &Person) -> f32 {
    match p.eyes {
        None => 0.6,
        Some(e) if e < SHUT => 0.0,
        Some(e) => 0.7 + 0.3 * ((e - SHUT) / (OPEN - SHUT)).min(1.0),
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Person {
    /// Share of the picture's area.
    pub area: f32,
    pub sharp: f32,
    /// Unknown when the face is turned away, tiny or covered.
    pub eyes: Option<f32>,
}

#[derive(Clone, Debug, Default)]
pub struct Shot {
    pub id: u32,
    pub taken: Option<i64>,
    pub hash: Option<u64>,
    pub sharp: f32,
    pub pick: i8,
    pub rating: i8,
    /// Damaged files are never proposed.
    pub broken: bool,
    /// None until the faces were looked for.
    pub people: Option<Vec<Person>>,
    pub camera: u32,
    pub name: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Why {
    /// Picked or starred by the photographer.
    Yours,
    /// Everybody's eyes are open here and not in every other frame of the scene.
    EyesOpen,
    /// The faces, or without faces the picture, are crispest here.
    Sharpest,
    /// The least bad: somebody's eyes seem closed in every frame.
    EyesClosed,
    /// The only usable frame of its scene.
    Only,
    /// No frame of the scene stands out.
    Alike,
    /// A second one from a long or varied scene.
    Another,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct Chosen {
    pub id: u32,
    pub why: Why,
    /// How many usable frames of the same scene it was chosen from, itself included.
    pub of: u32,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Moment {
    pub ids: Vec<u32>,
    pub from: Option<i64>,
    pub to: Option<i64>,
    /// In the order they were taken.
    pub chosen: Vec<Chosen>,
    pub scenes: u32,
    /// Some frames were not looked at yet, so nothing is proposed here for now.
    pub looking: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(tag = "type", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum Gap {
    /// No camera took anything.
    Quiet { from: i64, to: i64 },
    /// File numbers jump: perhaps a card that was not copied.
    Numbers { camera: u32, after: u32, before: u32, first: u32, last: u32 },
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Proposal {
    pub moments: Vec<Moment>,
    pub gaps: Vec<Gap>,
    pub chosen: u32,
    pub yours: u32,
    /// The most that could be proposed.
    pub most: u32,
}

fn yours(s: &Shot) -> bool {
    s.pick == 1 || (s.pick == 0 && s.rating > 0)
}
fn unseen(s: &Shot) -> bool {
    s.hash.is_none() && !s.broken
}
fn usable(s: &Shot) -> bool {
    s.pick != -1 && !s.broken
}

/// Faces smaller than this share of the largest one stand behind the people the picture is about.
pub const BEHIND: f32 = 0.2;

/// The people the picture is about; faces far behind them do not decide anything.
fn main_people(s: &Shot) -> Vec<Person> {
    let v = s.people.as_deref().unwrap_or_default();
    let top = v.iter().fold(0f32, |m, p| m.max(p.area));
    v.iter().filter(|p| p.area >= top * BEHIND).copied().collect()
}
fn shut(p: &[Person]) -> usize {
    p.iter().filter(|p| p.eyes.is_some_and(|e| e < SHUT)).count()
}

/// One frame against the others of its scene, higher is better.
fn score(s: &Shot, best_sharp: f32, best_face: f32, most_people: usize) -> f32 {
    let p = main_people(s);
    let open = if p.is_empty() { 1.0 } else { p.iter().map(openness).sum::<f32>() / p.len() as f32 };
    let face = if p.is_empty() || best_face <= 0.0 { 1.0 } else { mean_face(&p) / best_face };
    let people = if most_people == 0 { 1.0 } else { p.len() as f32 / most_people as f32 };
    2.0 * open + 0.8 * face + 0.5 * s.sharp / best_sharp.max(1e-6) + 0.4 * people
}
fn mean_face(p: &[Person]) -> f32 {
    p.iter().map(|p| p.sharp).sum::<f32>() / p.len().max(1) as f32
}

struct Scene<'a> {
    /// Best first, only usable frames.
    frames: Vec<&'a Shot>,
    why: Why,
    yours: Vec<&'a Shot>,
    /// How well its best frame stands on its own.
    worth: f32,
}

fn scene<'a>(all: Vec<&'a Shot>) -> Scene<'a> {
    let mut frames: Vec<&Shot> = all.iter().copied().filter(|s| usable(s)).collect();
    let mine = frames.iter().copied().filter(|s| yours(s)).collect();
    let best_sharp = frames.iter().fold(0f32, |m, s| m.max(s.sharp));
    let people: HashMap<u32, Vec<Person>> = frames.iter().map(|s| (s.id, main_people(s))).collect();
    let best_face = people.values().map(|p| mean_face(p)).fold(0f32, f32::max);
    let most = people.values().map(Vec::len).max().unwrap_or(0);
    let sc: HashMap<u32, f32> = frames.iter().map(|s| (s.id, score(s, best_sharp, best_face, most))).collect();
    // Equal scores keep the order they were taken in, so a proposal never flickers.
    frames.sort_by(|a, b| sc[&b.id].total_cmp(&sc[&a.id]).then(a.taken.cmp(&b.taken)).then(a.id.cmp(&b.id)));
    let (mut why, mut worth) = (Why::Alike, 0.0);
    if let Some(f) = frames.first() {
        let closed = |s: &Shot| shut(&people[&s.id]);
        let all_open = !people[&f.id].is_empty() && people[&f.id].iter().all(|p| p.eyes.is_some_and(|e| e >= OPEN));
        worth = if closed(f) > 0 { 0.5 } else { 1.0 };
        why = if closed(f) > 0 {
            Why::EyesClosed
        } else if frames.len() == 1 {
            Why::Only
        } else if all_open && frames.iter().any(|s| closed(s) > 0) {
            Why::EyesOpen
        } else {
            let measure = |s: &Shot| if best_face > 0.0 { mean_face(&people[&s.id]) } else { s.sharp };
            let low = frames.iter().map(|s| measure(s)).fold(f32::MAX, f32::min);
            if measure(f) > low * 1.12 { Why::Sharpest } else { Why::Alike }
        };
    }
    Scene { frames, why, yours: mine, worth }
}

/// 0 looks the same, 1 is another picture altogether.
fn apart(a: &Shot, b: &Shot) -> f32 {
    let look = match (a.hash, b.hash) {
        (Some(x), Some(y)) => ((x ^ y).count_ones() as f32 / 26.0).min(1.0),
        _ => 0.5,
    };
    let time = match (a.taken, b.taken) {
        (Some(x), Some(y)) => ((x - y).abs() as f32 / 60_000.0).min(1.0),
        _ => 0.5,
    };
    0.7 * look + 0.2 * time + if a.camera != b.camera { 0.1 } else { 0.0 }
}

/// `n` more frames from the scenes of one moment, given what is already in.
fn choose<'a>(scenes: &[Scene<'a>], n: usize) -> Vec<(&'a Shot, Why, u32)> {
    let of = |s: &Scene| s.frames.len() as u32;
    let mut out: Vec<(&Shot, Why, u32)> = scenes.iter().flat_map(|s| s.yours.iter().map(move |y| (*y, Why::Yours, of(s)))).collect();
    let goal = out.len() + n;
    // Per scene: what is still free, best first, how many are in, and how far its next frame is from all that is in.
    let mut free: Vec<std::iter::Peekable<_>> = scenes.iter().map(|s| s.frames.iter().copied().filter(|f| !yours(f)).peekable()).collect();
    let mut taken: Vec<usize> = scenes.iter().map(|s| s.yours.len()).collect();
    let mut near: Vec<Option<f32>> = vec![None; scenes.len()];
    while out.len() < goal {
        // First one of each scene, then a second one of each, and so on.
        let Some(round) = (0..scenes.len()).filter(|&i| free[i].peek().is_some()).map(|i| taken[i]).min() else { break };
        let mut best: Option<(f32, usize)> = None;
        for i in 0..scenes.len() {
            if taken[i] != round {
                continue;
            }
            let Some(f) = free[i].peek() else { continue };
            let d = *near[i].get_or_insert_with(|| out.iter().map(|o| apart(f, o.0)).fold(1.0, f32::min));
            let v = d + 0.6 * scenes[i].worth;
            // The earlier scene wins a tie, so the answer is always the same.
            if best.is_none_or(|(b, _)| v > b) {
                best = Some((v, i));
            }
        }
        let Some((_, i)) = best else { break };
        let Some(f) = free[i].next() else { break };
        out.push((f, if taken[i] == 0 { scenes[i].why } else { Why::Another }, of(&scenes[i])));
        taken[i] += 1;
        near[i] = None;
        for k in 0..scenes.len() {
            if let (Some(d), Some(x)) = (near[k].as_mut(), free[k].peek()) {
                *d = d.min(apart(x, f));
            }
        }
    }
    out
}

/// Shares `total` out: every moment one, then by how much happened in it.
fn share(total: usize, room: &[usize], weight: &[f32]) -> Vec<usize> {
    let mut got = vec![0usize; room.len()];
    let mut left = total;
    while left > 0 {
        // Highest average: the moment that is furthest behind its share comes next.
        let Some(i) = (0..room.len())
            .filter(|&i| got[i] < room[i])
            .max_by(|&a, &b| {
                let v = |i: usize| if got[i] == 0 { 1e6 + weight[i] } else { weight[i] / (got[i] + 1) as f32 };
                v(a).total_cmp(&v(b)).then(b.cmp(&a))
            })
        else {
            break;
        };
        got[i] += 1;
        left -= 1;
    }
    got
}

fn number(name: &str) -> Option<(&str, u32)> {
    let stem = name.rsplit_once('.').map_or(name, |x| x.0);
    let at = stem.len() - stem.bytes().rev().take_while(u8::is_ascii_digit).count();
    let n = &stem[at..];
    ((4..=6).contains(&n.len())).then(|| n.parse().ok().map(|v| (&stem[..at], v))).flatten()
}

fn gaps(timed: &[&Shot]) -> Vec<Gap> {
    let mut out: Vec<(i64, Gap)> = timed
        .windows(2)
        .filter_map(|w| {
            let (a, b) = (w[0].taken?, w[1].taken?);
            (b - a >= QUIET).then_some((a, Gap::Quiet { from: a, to: b }))
        })
        .collect();
    let mut bodies: HashMap<u32, Vec<&Shot>> = HashMap::new();
    for s in timed {
        bodies.entry(s.camera).or_default().push(s);
    }
    for (camera, v) in bodies {
        let mut n: Vec<(&str, u32, &Shot)> = v.iter().filter_map(|s| number(&s.name).map(|(p, n)| (p, n, *s))).collect();
        // Renamed files say nothing about the card they came from.
        if n.len() * 10 < v.len() * 9 {
            continue;
        }
        n.sort_by_key(|x| (x.0, x.1));
        for w in n.windows(2) {
            let (a, b) = (&w[0], &w[1]);
            // The clock must agree that the later number was taken later, or the counter started again.
            if a.0 == b.0 && b.1 - a.1 > HOLE && b.1 - a.1 < 5000 && a.2.taken <= b.2.taken {
                out.push((a.2.taken.unwrap_or(0), Gap::Numbers { camera, after: a.2.id, before: b.2.id, first: a.1 + 1, last: b.1 - 1 }));
            }
        }
    }
    out.sort_by_key(|g| g.0);
    out.into_iter().map(|g| g.1).take(200).collect()
}

/// `groups` are the bursts. `want` is about how many frames to end with, own picks included.
pub fn propose(shots: &[Shot], groups: &[Vec<u32>], want: usize) -> Proposal {
    let by_id: HashMap<u32, &Shot> = shots.iter().map(|s| (s.id, s)).collect();
    let mut timed: Vec<&Shot> = shots.iter().filter(|s| s.taken.is_some()).collect();
    timed.sort_by_key(|s| (s.taken, s.id));
    let mut runs: Vec<Vec<&Shot>> = vec![];
    for s in &timed {
        match runs.last_mut() {
            Some(r) if r.last().and_then(|l| l.taken).zip(s.taken).is_some_and(|(a, b)| b - a <= PAUSE) => r.push(s),
            _ => runs.push(vec![s]),
        }
    }
    let undated: Vec<&Shot> = shots.iter().filter(|s| s.taken.is_none()).collect();
    if !undated.is_empty() {
        runs.push(undated);
    }
    let group_of: HashMap<u32, usize> = groups.iter().enumerate().flat_map(|(i, g)| g.iter().map(move |id| (*id, i))).collect();
    let mut seen: HashSet<usize> = HashSet::new();
    let scenes: Vec<Vec<Scene>> = runs
        .iter()
        .map(|r| {
            let mut v = vec![];
            for s in r {
                match group_of.get(&s.id) {
                    // A burst belongs to the moment it starts in, even when it runs over a pause.
                    Some(g) => {
                        if seen.insert(*g) {
                            v.push(scene(groups[*g].iter().filter_map(|i| by_id.get(i).copied()).collect()));
                        }
                    }
                    None => v.push(scene(vec![s])),
                }
            }
            v
        })
        .collect();
    let mine: Vec<usize> = scenes.iter().map(|m| m.iter().map(|s| s.yours.len()).sum()).collect();
    let yours: usize = mine.iter().sum();
    let usable: Vec<usize> = scenes.iter().map(|m| m.iter().map(|s| s.frames.len()).sum()).collect();
    let most: usize = usable.iter().sum();
    let weight: Vec<f32> = scenes.iter().map(|m| (m.iter().filter(|s| !s.frames.is_empty()).count() as f32).sqrt()).collect();
    // Moments where the photographer already chose are served; they only get more when all others have some.
    let mut quota = share(want.max(yours).min(most), &usable, &weight);
    for (q, m) in quota.iter_mut().zip(&mine) {
        *q = (*q).max(*m);
    }
    let mut over = quota.iter().sum::<usize>().saturating_sub(want.max(yours));
    while over > 0 {
        let Some(i) = (0..quota.len()).filter(|&i| quota[i] > mine[i]).max_by(|&a, &b| {
            let v = |i: usize| quota[i] as f32 / weight[i].max(0.1);
            v(a).total_cmp(&v(b)).then(b.cmp(&a))
        }) else { break };
        quota[i] -= 1;
        over -= 1;
    }
    let mut chosen = 0;
    let moments = runs
        .iter()
        .zip(&scenes)
        .zip(quota.iter().zip(&mine))
        .map(|((r, sc), (q, m))| {
            let looking = r.iter().any(|s| unseen(s));
            let mut c = choose(sc, if looking { 0 } else { q - m });
            c.sort_by_key(|x| (x.0.taken, x.0.id));
            chosen += c.len() as u32;
            Moment {
                ids: r.iter().map(|s| s.id).collect(),
                from: r.first().and_then(|s| s.taken),
                to: r.last().and_then(|s| s.taken),
                chosen: c.into_iter().map(|(s, why, of)| Chosen { id: s.id, why, of }).collect(),
                scenes: sc.len() as u32,
                looking,
            }
        })
        .collect();
    Proposal { moments, gaps: gaps(&timed), chosen, yours: yours as u32, most: most as u32 }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shot(id: u32, t: i64) -> Shot {
        Shot { id, taken: Some(t * 1000), hash: Some((id as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15)), sharp: 10.0, people: Some(vec![]), name: format!("DSC_{:04}.NEF", id + 1), ..Default::default() }
    }
    fn face(eyes: f32, sharp: f32) -> Person {
        Person { area: 0.02, sharp, eyes: Some(eyes) }
    }
    fn ids(p: &Proposal) -> Vec<u32> {
        p.moments.iter().flat_map(|m| m.chosen.iter().map(|c| c.id)).collect()
    }

    #[test]
    fn open_eyes_go_before_sharpness_and_say_so() {
        let mut v: Vec<Shot> = (0..4).map(|i| shot(i, 0)).collect();
        v[0].people = Some(vec![face(0.05, 30.0), face(0.3, 30.0)]);
        v[1].people = Some(vec![face(0.3, 20.0), face(0.28, 20.0)]);
        v[2].people = Some(vec![face(0.3, 14.0), face(0.28, 14.0)]);
        v[3].people = Some(vec![face(0.3, 40.0), face(0.06, 40.0)]);
        let p = propose(&v, &[vec![0, 1, 2, 3]], 1);
        assert_eq!(p.moments[0].chosen, [Chosen { id: 1, why: Why::EyesOpen, of: 4 }]);
        for s in &mut v {
            s.people = Some(vec![face(0.05, 10.0)]);
        }
        assert_eq!(propose(&v, &[vec![0, 1, 2, 3]], 1).moments[0].chosen[0].why, Why::EyesClosed);
    }

    #[test]
    fn eyes_open_is_only_said_when_everybody_was_seen() {
        let mut v = vec![shot(0, 0), shot(1, 0)];
        v[0].people = Some(vec![face(0.3, 20.0), Person { eyes: None, ..face(0.0, 20.0) }]);
        v[1].people = Some(vec![face(0.05, 20.0), face(0.3, 20.0)]);
        let c = propose(&v, &[vec![0, 1]], 1).moments[0].chosen[0];
        assert_eq!((c.id, c.why), (0, Why::Alike));
        // Seen and open goes before not seen.
        v[1].people = Some(vec![face(0.3, 18.0), face(0.3, 18.0)]);
        assert_eq!(ids(&propose(&v, &[vec![0, 1]], 1)), [1]);
    }

    #[test]
    fn nothing_is_proposed_from_a_moment_still_being_looked_at() {
        let mut v: Vec<Shot> = (0..6).map(|i| shot(i, i as i64 / 3 * 100)).collect();
        v[4].hash = None;
        v[5].pick = 1;
        let p = propose(&v, &[], 4);
        assert_eq!(p.moments.iter().map(|m| m.looking).collect::<Vec<_>>(), [false, true]);
        assert!(!p.moments[0].chosen.is_empty());
        assert_eq!(p.moments[1].chosen.iter().map(|c| c.id).collect::<Vec<_>>(), [5], "own picks show at once");
        // A damaged file will never be looked at and must not hold the moment up.
        v[4].broken = true;
        assert!(!propose(&v, &[], 4).moments[1].looking);
    }

    #[test]
    fn a_blink_far_in_the_background_does_not_decide() {
        let mut v = vec![shot(0, 0), shot(1, 0)];
        v[0].people = Some(vec![face(0.3, 20.0), Person { area: 0.001, sharp: 3.0, eyes: Some(0.02) }]);
        v[1].people = Some(vec![face(0.3, 12.0)]);
        assert_eq!(ids(&propose(&v, &[vec![0, 1]], 1)), [0]);
    }

    #[test]
    fn every_moment_is_represented_before_a_busy_one_gets_more() {
        // 100 single frames in one long moment, then five short moments.
        let mut v: Vec<Shot> = (0..100).map(|i| shot(i, i as i64)).collect();
        v.extend((0..5).map(|i| shot(100 + i, 1000 + i as i64 * 100)));
        let p = propose(&v, &[], 10);
        assert_eq!(p.chosen, 10);
        assert_eq!(p.moments.iter().map(|m| m.chosen.len()).collect::<Vec<_>>(), [5, 1, 1, 1, 1, 1]);
        // Fewer wanted than moments: still exact, never two from one moment.
        let p = propose(&v, &[], 3);
        assert_eq!((p.chosen, p.moments.iter().map(|m| m.chosen.len()).max()), (3, Some(1)));
    }

    #[test]
    fn own_marks_always_win() {
        let mut v: Vec<Shot> = (0..6).map(|i| shot(i, i as i64)).collect();
        v[3].pick = 1;
        v[4].rating = 2;
        for i in [0, 1, 2] {
            v[i].pick = -1;
        }
        let p = propose(&v, &[], 1);
        assert_eq!((ids(&p), p.yours), (vec![3, 4], 2));
        let p = propose(&v, &[], 99);
        assert_eq!(ids(&p), [3, 4, 5]);
        assert_eq!(p.most, 3);
    }

    #[test]
    fn different_scenes_go_before_a_repeat() {
        let mut v: Vec<Shot> = (0..4).map(|i| shot(i, i as i64)).collect();
        for (s, h) in v.iter_mut().zip([0u64, 1, 3, u64::MAX]) {
            s.hash = Some(h);
        }
        assert!(ids(&propose(&v, &[], 2)).contains(&3));
        // Asking for more than there are scenes gives seconds from the bursts.
        let p = propose(&v, &[vec![0, 1, 2, 3]], 3);
        assert_eq!(p.moments[0].chosen.iter().filter(|c| c.why == Why::Another).count(), 2);
    }

    #[test]
    fn a_hole_in_the_numbers_and_a_quiet_hour_are_told() {
        let mut v: Vec<Shot> = (0..10).map(|i| shot(i, i as i64)).collect();
        v.extend((0..10).map(|i| shot(200 + i, 4000 + i as i64)));
        let g = propose(&v, &[], 5).gaps;
        assert_eq!(g, [
            Gap::Quiet { from: 9_000, to: 4_000_000 },
            Gap::Numbers { camera: 0, after: 9, before: 200, first: 11, last: 200 },
        ]);
        // A counter that started again, a second camera and renamed files are no holes.
        v[0].name = "DSC_9999.NEF".into();
        for s in &mut v[10..] {
            s.camera = 1;
        }
        assert!(!propose(&v, &[], 5).gaps.iter().any(|g| matches!(g, Gap::Numbers { .. })));
        assert_eq!(number("wedding.jpg"), None);
        assert_eq!(number("DSC_0042-2.jpg"), None);
    }

    #[test]
    fn the_same_question_gets_the_same_answer_and_five_thousand_frames_are_quick() {
        let mut v: Vec<Shot> = (0..5000).map(|i| shot(i, i as i64 * 7 + (i as i64 / 60) * 90)).collect();
        for s in &mut v {
            s.people = Some(vec![face(0.1 + (s.id % 7) as f32 / 20.0, (s.id % 11) as f32)]);
        }
        let g: Vec<Vec<u32>> = (0..1000).map(|i| (i * 5..i * 5 + 4).collect()).collect();
        let t = std::time::Instant::now();
        let a = propose(&v, &g, 600);
        eprintln!("5,000 frames in {:?}", t.elapsed());
        assert_eq!(a.chosen, 600);
        assert_eq!(a, propose(&v, &g, 600));
        assert!(propose(&[], &[], 10).moments.is_empty());
        // Files without a time are one single moment, the hardest case.
        for s in &mut v {
            s.taken = None;
        }
        let t = std::time::Instant::now();
        assert_eq!(propose(&v, &[], 5000).chosen, 5000);
        eprintln!("5,000 undated frames in {:?}", t.elapsed());
    }
}
