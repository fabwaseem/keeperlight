// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

import { describe, expect, it } from "vitest";
import type { Frame, Moment, Proposal, Why } from "./ipc";
import { momentAt, neighbour, replacement, rows } from "./shortlist";

const frames = Array.from({ length: 12 }, (_, id) => ({ id, shot: { taken: id * 1000 } }) as Frame);
const moment = (ids: number[], chosen: number[]): Moment => ({
  ids,
  from: ids[0] * 1000,
  to: ids[ids.length - 1] * 1000,
  chosen: chosen.map((id) => ({ id, why: "alike" as Why, of: 1 })),
  scenes: 1,
  looking: false,
});
const list = (...moments: Moment[]): Proposal => ({ moments, gaps: [], chosen: 0, yours: 0, most: 0 });

describe("shortlist", () => {
  it("steps along proposed frames, also from one that is not proposed", () => {
    expect(neighbour([1, 5, 9], frames, 5, 1)).toBe(9);
    expect(neighbour([1, 5, 9], frames, 9, 1)).toBe(9);
    expect(neighbour([1, 5, 9], frames, 6, 1)).toBe(9);
    expect(neighbour([1, 5, 9], frames, 6, -1)).toBe(5);
    expect(neighbour([1, 5, 9], frames, 11, 1)).toBe(9);
    expect(neighbour([1, 5, 9], frames, 11, -1)).toBe(9);
    expect(neighbour([], frames, 1, 1)).toBeUndefined();
  });

  it("goes to the replacement when the current frame drops out", () => {
    const old = list(moment([0, 1, 2, 3], [1]), moment([6, 7, 8], [7]));
    expect(replacement(old, list(moment([0, 1, 2, 3], [2]), moment([6, 7, 8], [7])), frames, 1)).toBe(2);
    // Nothing left in this moment: on to the next one.
    expect(replacement(old, list(moment([0, 1, 2, 3], []), moment([6, 7, 8], [7])), frames, 1)).toBe(7);
    // Still in, or chosen by hand from the film below: stay.
    expect(replacement(old, old, frames, 7)).toBe(7);
    expect(replacement(old, old, frames, 3)).toBe(3);
    expect(replacement(null, old, frames, null)).toBe(1);
    // Coming in from a frame that is not proposed.
    expect(replacement(null, old, frames, 8)).toBe(7);
  });

  it("cuts moments into strips and puts gaps where they happened", () => {
    const p = list(moment([0, 1, 2, 3, 4], [0, 1, 2, 3, 4]), moment([6, 7], []), moment([9, 10], [9]));
    p.gaps = [
      { type: "quiet", from: 4000, to: 6000 },
      { type: "numbers", camera: 0, after: 7, before: 9, first: 100, last: 140 },
    ];
    const say = (room: number) =>
      rows(p, room, 100).map((r) =>
        r.kind === "gap" ? r.gap.type : r.items.map((x) => ("part" in x ? x.part.length : x.type)),
      );
    expect(say(310)).toEqual([[3], [2], ["quiet", 0], "numbers", [1]]);
    p.gaps = [];
    // Without a gap between them, short moments share a row.
    expect(say(500)).toEqual([[4], [1, 0, 1]]);
    expect(momentAt(p.moments, 10)).toBe(2);
  });
});
