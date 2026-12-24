// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

import { describe, expect, it } from "vitest";
import { matchFaces, softer } from "./faces";
import { span } from "./format";
import type { Face } from "./ipc";

const at = (x: number, y = 0.4, w = 0.05, sharp = 10): Face => ({ x, y, w, h: w, sharp, eyes: null });

describe("matchFaces", () => {
  it("keeps one person in one row while the camera moves and detection order changes", () => {
    const rows = matchFaces([
      [at(0.2), at(0.3), at(0.4)],
      [at(0.44), at(0.24), at(0.34)],
      [at(0.28), at(0.38), at(0.48)],
    ]);
    expect(rows.map((r) => r.cells)).toEqual([
      [0, 1, 0],
      [1, 2, 1],
      [2, 0, 2],
    ]);
  });
  it("leaves a gap for a missing face and gives a newcomer a row at the end", () => {
    const rows = matchFaces([[at(0.2), at(0.6)], [at(0.6)], [at(0.2), at(0.6), at(0.9, 0.1, 0.06)]]);
    expect(rows.map((r) => r.cells)).toEqual([
      [0, null, 0],
      [1, 0, 1],
      [null, null, 2],
    ]);
  });
  it("does not join a small face behind a large one", () => {
    expect(matchFaces([[at(0.4, 0.4, 0.2)], [at(0.47, 0.47, 0.04)]])).toHaveLength(2);
  });
  it("copes with nothing", () => {
    expect(matchFaces([])).toEqual([]);
    expect(matchFaces([[], []])).toEqual([]);
  });
  it("calls a face softer only when it is clearly behind the best in its row", () => {
    const f = [[at(0.2, 0.4, 0.05, 20)], [at(0.2, 0.4, 0.05, 15)], [at(0.2, 0.4, 0.05, 8)]];
    const [row] = matchFaces(f);
    expect([0, 1, 2].map((c) => softer(row, f, c))).toEqual([false, false, true]);
  });
});

it("says a clock difference in plain units", () => {
  expect(span(3_792_000)).toBe("1 h 3 min 12 s");
  expect(span(86_400_000)).toBe("1 day");
  expect(span(200)).toBe("0 s");
});
