// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

import type { Chosen, Frame, Gap, Moment, Proposal, Why } from "./ipc";

export const proposed = (p: Proposal | null) => p?.moments.flatMap((m) => m.chosen.map((c) => c.id)) ?? [];

/** The moment a frame is shown in. Bursts can reach over a pause, so being chosen counts first. */
export function momentAt(all: Moment[], id: number | null) {
  if (id === null) return 0;
  const i = all.findIndex((m) => m.chosen.some((c) => c.id === id));
  return i >= 0
    ? i
    : Math.max(
        0,
        all.findIndex((m) => m.ids.includes(id)),
      );
}

const earlier = (a: Frame, b: Frame) =>
  (a.shot.taken ?? Number.MAX_SAFE_INTEGER) - (b.shot.taken ?? Number.MAX_SAFE_INTEGER) || a.id - b.id;

/** `n` steps along the proposed frames, also from a frame that is not one of them. */
export function neighbour(list: number[], frames: Frame[], current: number | null, n: number) {
  if (!list.length) return undefined;
  if (current === null || !frames[current]) return list[0];
  const clamp = (i: number) => list[Math.min(list.length - 1, Math.max(0, i))];
  const at = list.indexOf(current);
  if (at >= 0) return clamp(at + n);
  const next = list.findIndex((i) => earlier(frames[i], frames[current]) > 0);
  const after = next < 0 ? list.length : next;
  return n > 0 ? clamp(after + n - 1) : clamp(after + n);
}

/**
 * Where to stand after the proposal changed. When the current frame dropped out, the one that took its
 * place in the same moment, so rejecting shows the next best at once.
 */
export function replacement(
  old: Proposal | null,
  now: Proposal,
  frames: Frame[],
  current: number | null,
): number | null {
  const list = proposed(now);
  if (current === null) return list[0] ?? now.moments[0]?.ids[0] ?? null;
  // Coming in: start on what is proposed for the moment the user was in.
  if (!old && !list.includes(current))
    return now.moments[momentAt(now.moments, current)]?.chosen[0]?.id ?? current;
  const was = old?.moments[momentAt(old.moments, current)]?.chosen.map((c) => c.id) ?? [];
  // A frame the user went to in the film below, or one that is still in, stays.
  if (!was.includes(current) || list.includes(current)) return current;
  const here = now.moments[momentAt(now.moments, current)]?.chosen.map((c) => c.id) ?? [];
  return (
    here.find((i) => !was.includes(i)) ?? neighbour(here.length ? here : list, frames, current, 1) ?? current
  );
}

export const WHY: Record<Why, string> = {
  yours: "Your pick",
  eyesOpen: "Eyes open",
  sharpest: "Sharpest",
  eyesClosed: "Eyes closed?",
  only: "",
  alike: "All alike",
  another: "Another view",
};
export const reason = (c: Chosen, f: Frame) =>
  c.why === "yours" ? (f.pick === 1 ? "Your pick" : "Your stars") : WHY[c.why];

/** A piece of film: all or part of what was chosen from one moment. */
export interface Strip {
  at: number;
  moment: Moment;
  part: Chosen[];
  /** Not the first piece of its moment. */
  more: boolean;
}
export type Quiet = Extract<Gap, { type: "quiet" }>;
export type Missing = Extract<Gap, { type: "numbers" }>;
export type Row = { kind: "strips"; items: (Strip | Quiet)[] } | { kind: "gap"; gap: Missing };

export const stripWidth = (n: number, frame: number) => Math.max(1, n) * frame + 10;
export const BETWEEN = 20;
export const PAUSE_WIDTH = 92;

/** Moments and pauses side by side while they fit, long moments cut into several strips. */
export function rows(p: Proposal, room: number, frame: number): Row[] {
  const out: Row[] = [];
  const after = new Map<number, Gap[]>();
  for (const g of p.gaps) {
    const i =
      g.type === "quiet"
        ? p.moments.findLastIndex((m) => m.to !== null && m.to <= g.from)
        : p.moments.findIndex((m) => m.ids.includes(g.after));
    after.set(i, [...(after.get(i) ?? []), g]);
  }
  const most = Math.max(1, Math.floor((room - 10) / frame));
  let line: (Strip | Quiet)[] = [];
  let used = 0;
  const flush = () => {
    if (line.length) out.push({ kind: "strips", items: line });
    line = [];
    used = 0;
  };
  const add = (item: Strip | Quiet, w: number) => {
    if (used && used + BETWEEN + w > room) flush();
    used += w + (used ? BETWEEN : 0);
    line.push(item);
  };
  p.moments.forEach((moment, at) => {
    for (let i = 0; i === 0 || i < moment.chosen.length; i += most) {
      const part = moment.chosen.slice(i, i + most);
      add({ at, moment, part, more: i > 0 }, stripWidth(part.length, frame));
    }
    for (const gap of after.get(at) ?? []) {
      if (gap.type === "quiet") add(gap, PAUSE_WIDTH);
      else {
        flush();
        out.push({ kind: "gap", gap });
      }
    }
  });
  flush();
  return out;
}
