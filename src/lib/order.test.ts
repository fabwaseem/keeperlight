// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

import { describe, expect, it } from "vitest";
import type { Frame } from "./ipc";
import { buildOrder, missedMoments, moments, NO_FILTER, settle, sharpest } from "./order";

const frame = (id: number, o: Partial<Frame> & { taken?: number | null } = {}): Frame => ({
  id,
  name: `IMG_${id}.NEF`,
  folder: "",
  size: 1,
  raw: true,
  companion: null,
  rating: 0,
  pick: 0,
  label: "",
  sharp: null,
  error: null,
  previewEdge: 0,
  clock: 0,
  ...o,
  shot: {
    make: null,
    model: "Nikon Z 8",
    serial: null,
    lens: "85mm",
    taken: o.taken === undefined ? id * 1000 : o.taken,
    shutter: null,
    aperture: null,
    iso: null,
    focal: null,
    width: 1,
    height: 1,
    orientation: 1,
    adobeRgb: false,
    ...o.shot,
  },
});
const run = (f: Frame[], q = {}, g: number[][] = [], stacked = false, open: number[] = []) =>
  buildOrder(f, g, { ...NO_FILTER, ...q }, "time", stacked, new Set(open));

describe("buildOrder", () => {
  it("sorts by time, undated last, then by natural name", () => {
    const f = [
      frame(0, { taken: null }),
      frame(1, { taken: 5 }),
      frame(2, { taken: 5 }),
      frame(3, { taken: 1 }),
    ];
    f[1].name = "IMG_10.NEF";
    f[2].name = "IMG_9.NEF";
    expect(run(f).ids).toEqual([3, 2, 1, 0]);
  });

  it("combines every filter", () => {
    const f = [
      frame(0, { pick: 1, rating: 4, label: "Red" }),
      frame(1, { pick: 1, rating: 2, label: "Red" }),
      frame(2, { pick: -1, rating: 5 }),
      frame(3, { rating: 5, label: "Select" }),
    ];
    expect(run(f, { picks: [1] }).ids).toEqual([0, 1]);
    expect(run(f, { picks: [1, 0], stars: 3 }).ids).toEqual([0, 3]);
    expect(run(f, { labels: ["Red"] }).ids).toEqual([0, 1, 3]);
    expect(run(f, { from: 1000, to: 2000 }).ids).toEqual([1, 2]);
    expect(run(f, { camera: "Canon" }).ids).toEqual([]);
    expect(run(f, { text: "img_2" }).ids).toEqual([2]);
  });

  it("covers a stack with its pick and never hides unmatched frames silently", () => {
    const f = [frame(0, { pick: -1 }), frame(1), frame(2, { pick: 1 }), frame(3)];
    const o = run(f, {}, [[0, 1, 2]], true);
    expect(o.ids).toEqual([2, 3]);
    expect(o.stacks.get(2)).toBe(3);
    expect(run(f, { picks: [0] }, [[0, 1, 2]], true).ids).toEqual([1, 3]);
    expect(run(f, {}, [[0, 1, 2]], true, [0]).ids).toEqual([0, 1, 2, 3]);
  });
});

describe("settle", () => {
  it("moves to the next surviving frame, then the previous", () => {
    expect(settle([1, 2, 3, 4], [1, 4], 2)).toBe(4);
    expect(settle([1, 2, 3], [1, 2], 3)).toBe(2);
    expect(settle([1], [], 1)).toBeNull();
    expect(settle([1, 2], [1, 2], 2)).toBe(2);
  });
});

describe("sharpest", () => {
  it("only hints when the difference is clear", () => {
    const f = [
      frame(0, { sharp: 10 }),
      frame(1, { sharp: 9.5 }),
      frame(2, { sharp: 5 }),
      frame(3, { sharp: 10 }),
    ];
    expect([...sharpest(f, [[0, 1]])]).toEqual([]);
    expect([...sharpest(f, [[0, 1, 2]])]).toEqual([0]);
    expect([...sharpest(f, [[3]])]).toEqual([]);
  });
});

describe("moments", () => {
  const f = [
    frame(0, { taken: 0 }),
    frame(1, { taken: 20_000 }),
    frame(2, { taken: 50_000 }),
    frame(3, { taken: 80_001 }),
    frame(4, { taken: 200_000 }),
    frame(5, { taken: null }),
  ];
  const ids = (l: Frame[]) => missedMoments(l);
  it("starts a new one only after a pause", () => {
    expect(moments(f).map((m) => m.map((x) => x.id))).toEqual([[0, 1, 2], [3], [4]]);
  });
  it("counts picks and stars as kept, and a full reject as decided", () => {
    const with_ = (o: Record<number, Partial<Frame>>) => f.map((x) => ({ ...x, ...o[x.id] }));
    expect(ids(f)).toEqual([[0, 1, 2], [3], [4]]);
    expect(ids(with_({ 1: { pick: 1 }, 3: { rating: 2 }, 4: { pick: -1 } }))).toEqual([]);
    expect(ids(with_({ 1: { pick: -1, rating: 4 }, 3: { pick: 1 }, 4: { pick: 1 } }))).toEqual([[0, 1, 2]]);
  });
  it("filters the list and lets a moment go once it has a pick", () => {
    expect(run(f, { missed: true }).ids).toEqual([0, 1, 2, 3, 4]);
    f[1] = { ...f[1], pick: 1 };
    expect(run(f, { missed: true }).ids).toEqual([3, 4]);
  });
});
