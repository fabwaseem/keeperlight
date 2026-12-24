// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

import type { Frame, Pick } from "./ipc";

export interface Filter {
  picks: Pick[];
  stars: number;
  labels: string[];
  camera: string;
  lens: string;
  text: string;
  /** Only moments in which nothing was kept yet. */
  missed: boolean;
  /** Capture time range in ms, camera clock. */
  from: number | null;
  to: number | null;
}
export const NO_FILTER: Filter = {
  picks: [],
  stars: 0,
  labels: [],
  camera: "",
  lens: "",
  text: "",
  missed: false,
  from: null,
  to: null,
};
export type Sort = "time" | "name" | "rating";
export const LABELS = ["Red", "Yellow", "Green", "Blue", "Purple"] as const;
const BRIDGE: Record<string, string> = {
  Select: "Red",
  Second: "Yellow",
  Approved: "Green",
  Review: "Blue",
  "To Do": "Purple",
};
/** Bridge's default label names mean the same five colours. */
export const labelColour = (l: string) => BRIDGE[l] ?? l;

export function isFiltered(f: Filter) {
  return (
    f.picks.length > 0 ||
    f.stars > 0 ||
    f.labels.length > 0 ||
    !!f.camera ||
    !!f.lens ||
    !!f.text.trim() ||
    f.missed ||
    f.from !== null ||
    f.to !== null
  );
}

export function matches(f: Frame, q: Filter) {
  if (q.picks.length && !q.picks.includes(f.pick)) return false;
  if (f.rating < q.stars) return false;
  if (q.labels.length && !q.labels.includes(labelColour(f.label))) return false;
  if (q.camera && f.shot.model !== q.camera) return false;
  if (q.lens && f.shot.lens !== q.lens) return false;
  const t = f.shot.taken;
  if (q.from !== null && (t === null || t < q.from)) return false;
  if (q.to !== null && (t === null || t > q.to)) return false;
  const text = q.text.trim().toLowerCase();
  return !text || `${f.folder}/${f.name}`.toLowerCase().includes(text);
}

const names = new Intl.Collator("en", { numeric: true, sensitivity: "base" });
function compare(sort: Sort) {
  const name = (a: Frame, b: Frame) => names.compare(a.name, b.name) || a.id - b.id;
  // Frames without a time go last instead of pretending to be from 1970.
  const time = (a: Frame, b: Frame) =>
    (a.shot.taken ?? Number.MAX_SAFE_INTEGER) - (b.shot.taken ?? Number.MAX_SAFE_INTEGER) || name(a, b);
  if (sort === "name") return name;
  if (sort === "rating") return (a: Frame, b: Frame) => b.rating - a.rating || b.pick - a.pick || time(a, b);
  return time;
}

/** A pause longer than this starts a new moment. */
export const PAUSE = 30_000;
/** Runs of photos without a long pause, all cameras together. Frames without a time are left out. */
export function moments(frames: Frame[]): Frame[][] {
  const v = frames.filter((f) => f.shot.taken !== null).sort(compare("time"));
  const out: Frame[][] = [];
  let last = Number.NEGATIVE_INFINITY;
  for (const f of v) {
    const t = f.shot.taken ?? 0;
    if (t - last > PAUSE) out.push([]);
    out[out.length - 1].push(f);
    last = t;
  }
  return out;
}
/** Moments with nothing picked or starred. One where every frame was rejected was a decision, not a miss. */
export function missedMoments(frames: Frame[]): number[][] {
  return moments(frames)
    .filter((m) => !m.some((f) => f.pick === 1 || (f.pick === 0 && f.rating > 0)))
    .filter((m) => m.some((f) => f.pick !== -1))
    .map((m) => m.map((f) => f.id));
}

/** One camera body, the way Rust names it. */
export const bodyOf = (f: Frame) => `${f.shot.model ?? ""}|${f.shot.serial ?? ""}`;

export interface Order {
  ids: number[];
  /** Collapsed stacks: shown frame to number of frames behind it. */
  stacks: Map<number, number>;
}

export function buildOrder(
  frames: Frame[],
  groups: number[][],
  filter: Filter,
  sort: Sort,
  stacked: boolean,
  open: Set<number>,
): Order {
  const missed = filter.missed ? new Set(missedMoments(frames).flat()) : null;
  const shown = frames.filter((f) => matches(f, filter) && (!missed || missed.has(f.id))).sort(compare(sort));
  const stacks = new Map<number, number>();
  if (!stacked) return { ids: shown.map((f) => f.id), stacks };
  const groupOf = indexGroups(groups);
  const members = new Map<number, Frame[]>();
  for (const f of shown) {
    const g = groupOf.get(f.id);
    if (g === undefined || open.has(g)) continue;
    const m = members.get(g);
    if (m) m.push(f);
    else members.set(g, [f]);
  }
  const cover = new Map<number, number>();
  for (const [g, m] of members) {
    // A pick stands for its burst; otherwise the first frame that is not rejected.
    const c = m.find((f) => f.pick === 1) ?? m.find((f) => f.pick === 0) ?? m[0];
    cover.set(g, c.id);
    if (m.length > 1) stacks.set(c.id, m.length);
  }
  const ids = shown
    .filter((f) => {
      const g = groupOf.get(f.id);
      return g === undefined || open.has(g) || cover.get(g) === f.id;
    })
    .map((f) => f.id);
  return { ids, stacks };
}

export function indexGroups(groups: number[][]) {
  const m = new Map<number, number>();
  groups.forEach((g, i) => {
    for (const id of g) m.set(id, i);
  });
  return m;
}

/** The sharpest frame of each burst, only when it is clearly ahead of the softest. */
export function sharpest(frames: Frame[], groups: number[][]) {
  const s = new Set<number>();
  for (const g of groups) {
    const v = g.map((id) => frames[id]).filter((f) => f && f.sharp !== null);
    if (v.length < 2) continue;
    const by = v.toSorted((a, b) => (b.sharp ?? 0) - (a.sharp ?? 0));
    if ((by[0].sharp ?? 0) > (by[by.length - 1].sharp ?? 0) * 1.12) s.add(by[0].id);
  }
  return s;
}

/** Where to go when the current frame disappears from the list: its nearest survivor. */
export function settle(before: number[], after: number[], current: number | null): number | null {
  if (!after.length) return null;
  if (current === null) return after[0];
  const keep = new Set(after);
  if (keep.has(current)) return current;
  const at = before.indexOf(current);
  if (at < 0) return after[0];
  for (let i = at; i < before.length; i++) if (keep.has(before[i])) return before[i];
  for (let i = at; i >= 0; i--) if (keep.has(before[i])) return before[i];
  return after[0];
}
