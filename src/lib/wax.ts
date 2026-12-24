// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

// Grease-pencil marks. Drawn once at start-up as small pictures, so thousands can scroll cheaply.
function random(seed: number) {
  let s = seed * 7919 + 17;
  return () => {
    s = (s * 16807) % 2147483647;
    return s / 2147483647;
  };
}
type P = [number, number];

function stroke(g: CanvasRenderingContext2D, pts: P[], width: number, r: () => number) {
  // Waxy pencil: many short, slightly displaced dabs with gaps where it skipped over the surface.
  let phase = r() * 9;
  for (let i = 1; i < pts.length; i++) {
    const [x0, y0] = pts[i - 1];
    const [x1, y1] = pts[i];
    const n = Math.max(1, Math.ceil(Math.hypot(x1 - x0, y1 - y0) / 0.8));
    for (let k = 0; k < n; k++) {
      const t = k / n;
      phase += 0.03;
      const along = (i + t) / pts.length;
      const taper = Math.min(1, along * 9 + 0.35, (1 - along) * 7 + 0.3);
      const w = width * taper * (0.86 + 0.14 * Math.sin(phase * 2.1));
      for (let d = 0; d < 7; d++) {
        const a = r() * Math.PI * 2;
        const q = Math.sqrt(r()) * w * 0.5;
        g.globalAlpha = r() < 0.16 ? 0.05 : 0.35 + r() * 0.5;
        const s = 1.1 + r() * 1.7;
        g.fillRect(x0 + (x1 - x0) * t + Math.cos(a) * q, y0 + (y1 - y0) * t + Math.sin(a) * q, s, s);
      }
    }
  }
}

function draw(kind: "ring" | "cross", seed: number, colour: string) {
  const c = document.createElement("canvas");
  c.width = 300;
  c.height = 200;
  const g = c.getContext("2d");
  if (!g) return "";
  const r = random(seed);
  const w = 8.5;
  const both = (f: () => void) => {
    // A thin dark edge keeps the wax readable on a pale photo.
    g.fillStyle = "rgba(0,0,0,.5)";
    g.save();
    g.translate(1, 1.6);
    f();
    g.restore();
  };
  const marks: P[][] = [];
  if (kind === "ring") {
    const pts: P[] = [];
    const start = -0.9 + r() * 0.5;
    const turn = Math.PI * 2 + 0.45 + r() * 0.3;
    const sx = 134 + r() * 5;
    const sy = 86 + r() * 5;
    for (let i = 0; i <= 90; i++) {
      const t = i / 90;
      const a = start + turn * t;
      const grow = 0.955 + t * 0.05;
      // Between an ellipse and a rectangle, the way people circle a frame.
      const p = 2.9;
      const cs = Math.cos(a);
      const sn = Math.sin(a);
      const k = (Math.abs(cs) ** p + Math.abs(sn) ** p) ** (-1 / p);
      pts.push([
        150 + cs * k * sx * grow + Math.sin(a * 3 + seed) * 2.4,
        100 + sn * k * sy * grow + Math.cos(a * 2 + seed) * 2,
      ]);
    }
    marks.push(pts);
  } else {
    const line = (x0: number, y0: number, x1: number, y1: number) => {
      const bend = (r() - 0.5) * 16;
      return Array.from({ length: 30 }, (_, i): P => {
        const t = i / 29;
        return [
          x0 + (x1 - x0) * t + bend * Math.sin(t * Math.PI),
          y0 + (y1 - y0) * t + bend * Math.sin(t * 3),
        ];
      });
    };
    const j = () => (r() - 0.5) * 16;
    marks.push(
      line(30 + j(), 22 + j(), 270 + j(), 178 + j()),
      line(268 + j(), 24 + j(), 34 + j(), 176 + j()),
    );
  }
  for (const m of marks) {
    const at = seed * 31;
    both(() => stroke(g, m, w * 0.9, random(at)));
    g.fillStyle = colour;
    stroke(g, m, w, random(at));
    stroke(g, m, w * 0.7, random(at + 1));
  }
  return c.toDataURL("image/png");
}

const COLOURS = { ring: "#ffa02e", cross: "#ff5140" };
const made = new Map<string, string>();
/** A slightly different drawing for each frame, always the same one for the same frame. */
export function wax(kind: "ring" | "cross", id: number) {
  const n = (id * 7) % 5;
  const k = kind + n;
  let v = made.get(k);
  if (!v) {
    v = `url(${draw(kind, n + 1, COLOURS[kind])})`;
    made.set(k, v);
  }
  return v;
}
