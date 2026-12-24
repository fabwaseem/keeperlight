// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

import { expect, it, vi } from "vitest";

vi.mock("./ipc", () => ({ pixelUrl: {} }));
const { place } = await import("./renderer");

const pane = (scale: number | null, x = 0.5, y = 0.5) => ({ w: 1000, h: 800, zoom: { scale, x, y } });

it("fits the picture and centres it", () => {
  expect(place(pane(null), [6000, 4000])).toMatchObject({ x: 0, w: 1000, y: 67 });
  expect(place(pane(null), [4000, 6000]).h).toBe(800);
});
it("never enlarges a small picture just to fill the stage", () => {
  expect(place(pane(null), [500, 400])).toMatchObject({ x: 250, y: 200, scale: 1 });
});
it("keeps the picture edge inside the pane at 100%", () => {
  expect(place(pane(1, 0, 0), [6000, 4000])).toMatchObject({ x: 0, y: 0 });
  expect(place(pane(1, 1, 1), [6000, 4000])).toMatchObject({ x: -5000, y: -3200 });
  expect(place(pane(1, 0.5, 0.5), [6000, 4000])).toMatchObject({ x: -2500, y: -1600 });
});
