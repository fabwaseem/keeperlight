// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

import type { Face } from "./ipc";

const cx = (f: Face) => f.x + f.w / 2;
const cy = (f: Face) => f.y + f.h / 2;
const size = (f: Face) => Math.max(f.w, f.h);
const middle = (v: number[]) => v.toSorted((a, b) => a - b)[Math.floor(v.length / 2)] ?? 0;

/** Nearest pairs first; a face is used once and must have about the same size. */
function pairs(from: Face[], to: Face[], dx: number, dy: number, reach: number) {
  const all: [number, number, number][] = [];
  from.forEach((a, i) => {
    to.forEach((b, j) => {
      const s = Math.max(size(a), size(b));
      const d = Math.hypot(cx(b) - dx - cx(a), cy(b) - dy - cy(a)) / s;
      const r = size(a) / size(b);
      if (d <= reach && r > 0.55 && r < 1.8) all.push([d, i, j]);
    });
  });
  all.sort((a, b) => a[0] - b[0]);
  const used = [new Set<number>(), new Set<number>()];
  return all.filter(([, i, j]) => {
    if (used[0].has(i) || used[1].has(j)) return false;
    used[0].add(i);
    used[1].add(j);
    return true;
  });
}

export interface Row {
  /** Index into that frame's faces, or null where this face was not found. */
  cells: (number | null)[];
}

/**
 * Lines up the same place in the picture across frames, so one row shows one person of a group
 * portrait. It goes by position and size alone; nobody is recognised.
 */
export function matchFaces(frames: Face[][]): Row[] {
  const start = frames.reduce((b, f, i) => (f.length > frames[b].length ? i : b), 0);
  if (!frames[start]?.length) return [];
  const rows = frames[start].map((face, i) => ({
    at: face,
    cells: frames.map((_, c): number | null => (c === start ? i : null)),
  }));
  // Outwards from the fullest frame, so slow movement is followed step by step.
  const order = frames.map((_, i) => i).filter((i) => i !== start);
  order.sort((a, b) => Math.abs(a - start) - Math.abs(b - start) || a - b);
  for (const c of order) {
    const known = rows.map((r) => r.at);
    // The camera moves between frames: first find that shift, then match around it.
    const rough = pairs(known, frames[c], 0, 0, 1.3);
    const dx = middle(rough.map(([, i, j]) => cx(frames[c][j]) - cx(known[i])));
    const dy = middle(rough.map(([, i, j]) => cy(frames[c][j]) - cy(known[i])));
    const got = pairs(known, frames[c], dx, dy, 0.9);
    for (const [, i, j] of got) {
      rows[i].cells[c] = j;
      rows[i].at = frames[c][j];
    }
    const taken = new Set(got.map(([, , j]) => j));
    frames[c].forEach((face, j) => {
      if (!taken.has(j)) rows.push({ at: face, cells: frames.map((_, k) => (k === c ? j : null)) });
    });
  }
  const seen = (r: Row) => r.cells.filter((x) => x !== null).length;
  const often = (r: Row) => (seen(r) * 2 >= frames.length ? 0 : 1);
  return rows
    .toSorted((a, b) => often(a) - often(b) || size(b.at) - size(a.at))
    .map(({ cells }) => ({ cells }));
}

/** Clearly less crisp than the best one in the same row. */
export function softer(row: Row, frames: Face[][], c: number) {
  const v = row.cells.map((n, i) => (n === null ? 0 : (frames[i][n]?.sharp ?? 0)));
  return row.cells[c] !== null && v[c] < Math.max(...v) * 0.6;
}
