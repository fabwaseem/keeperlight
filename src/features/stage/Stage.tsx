// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import { IconButton, Tip } from "../../components/ui/controls";
import { Icon } from "../../components/ui/Icon";
import { Dot, Name, Rated } from "../../components/ui/Marks";
import { Notes, useDialogOpen } from "../../components/ui/Notes";
import { ipc } from "../../lib/ipc";
import { type Pane, place, Renderer } from "../../lib/renderer";
import { comparePanes, fail, setZoom, toggle, toggleZoom, useStore, zoomOf } from "../../lib/store";

const GAP = 2;
/** Height of the caption under each compared frame. Captions never cover a photo. */
const SLIP = 24;
/** Even rows or columns, whichever wastes less of the stage. */
function layout(n: number, w: number, h: number, slip: number) {
  const cols = n === 1 ? 1 : n === 4 ? 2 : w >= h * 1.1 ? n : 1;
  const rows = Math.ceil(n / cols);
  const pw = (w - GAP * (cols - 1)) / cols;
  const ph = (h - GAP * (rows - 1)) / rows;
  return Array.from({ length: n }, (_, i) => ({
    x: (i % cols) * (pw + GAP),
    y: Math.floor(i / cols) * (ph + GAP),
    w: pw,
    h: Math.max(1, ph - slip),
  }));
}
const greyOf = (css: string): [number, number, number] => {
  const m = /^#(..)(..)(..)/.exec(css.trim());
  return m
    ? ([1, 2, 3].map((i) => Number.parseInt(m[i], 16) / 255) as [number, number, number])
    : [0.1, 0.1, 0.1];
};

export function Stage({ theme }: { theme: string }) {
  const s = useStore();
  const { view, frames, current, compare, order, generation, peaking, clipping, forward, best } = s;
  const canvas = useRef<HTMLCanvasElement>(null);
  const box = useRef<HTMLDivElement>(null);
  const [renderer, setRenderer] = useState<Renderer | null>(null);
  const [broken, setBroken] = useState("");
  const [size, setSize] = useState({ w: 0, h: 0, k: 1 });
  const [states, setStates] = useState(new Map<number, string>());

  useEffect(() => {
    if (!canvas.current) return;
    try {
      const r = new Renderer(canvas.current);
      r.onState = (next) =>
        setStates((old) =>
          old.size === next.size && [...next].every(([k, v]) => old.get(k) === v) ? old : next,
        );
      setRenderer(r);
      return () => r.dispose();
    } catch (e) {
      setBroken(e instanceof Error ? e.message : String(e));
    }
  }, []);

  useLayoutEffect(() => {
    const el = box.current;
    const c = canvas.current;
    if (!el || !c) return;
    const o = new ResizeObserver(() => {
      const k = window.devicePixelRatio;
      const r = el.getBoundingClientRect();
      c.width = Math.round(r.width * k);
      c.height = Math.round(r.height * k);
      setSize({ w: r.width, h: r.height, k });
    });
    o.observe(el);
    return () => o.disconnect();
  }, []);

  const ids = useMemo(
    () => (view === "compare" ? compare : current === null ? [] : [current]),
    [view, compare, current],
  );
  const boxes = useMemo(
    () => layout(ids.length, size.w, size.h, view === "compare" ? SLIP : 0),
    [ids.length, size.w, size.h, view],
  );
  // One size for every pane, so moving between views reuses what is already decoded.
  const edge = Math.min(3840, Math.max(1280, Math.ceil((Math.max(size.w, size.h) * size.k) / 256) * 256));

  const { zoom, zooms, linked } = s;
  const panes = useMemo<Pane[]>(
    () =>
      ids.map((id, i) => {
        const f = frames[id];
        const k = size.k;
        const b = boxes[i];
        const { width: w, height: h, orientation: o } = f.shot;
        // The stored preview decides what 100% means, unless it is so small that the RAW gets developed.
        const sensor = Math.max(w, h);
        const long = (f.previewEdge * 2 >= sensor ? f.previewEdge : sensor) || 3000;
        const r = w && h ? long / Math.max(w, h) : 1;
        const g: [number, number] =
          w && h ? [Math.round(w * r), Math.round(h * r)] : [long, Math.round(long / 1.5)];
        return {
          id,
          x: Math.round(b.x * k),
          y: Math.round(b.y * k),
          w: Math.round(b.w * k),
          h: Math.round(b.h * k),
          zoom: view === "compare" && !linked ? (zooms[id] ?? zoom) : zoom,
          guess: o >= 5 ? [g[1], g[0]] : g,
        };
      }),
    [ids, boxes, frames, size.k, zoom, zooms, linked, view],
  );

  // biome-ignore lint/correctness/useExhaustiveDependencies: the theme changes the --stage colour read below
  useEffect(() => {
    if (!renderer || !size.w) return;
    const stage = greyOf(getComputedStyle(document.documentElement).getPropertyValue("--stage"));
    renderer.show(generation, edge, panes, { peaking, clipping, stage });
  }, [renderer, generation, edge, panes, peaking, clipping, size, theme]);

  // Look ahead: a few neighbours on the graphics card, more of them decoded in Rust.
  useEffect(() => {
    if (!renderer || !size.w || current === null) return;
    const at = order.indexOf(current);
    const d = forward ? 1 : -1;
    const near = (l: number[]) => l.map((n) => order[at + n * d]).filter((i) => i !== undefined);
    const t = setTimeout(() => {
      const zoomed = zoomOf(useStore.getState(), current).scale !== null;
      ipc
        .lookAhead(
          near([1, 2, 3, 4, -1, 5, 6, 7, 8, -2, 9, 10, 11, 12, -3]),
          [current, ...near(zoomed ? [1, 2] : [])],
          edge,
        )
        .catch(() => {});
      renderer.want([...compare, ...near([1, 2, 3, -1, 4, -2])]);
    }, 25);
    return () => clearTimeout(t);
  }, [renderer, current, order, forward, edge, size.w, compare]);

  const zoomAt = useCallback(
    (pane: Pane, px: number, py: number, scale: number | null) => {
      if (!renderer) return;
      const full = renderer.fullOf(pane);
      const at = place(pane, full);
      const cx = (px - at.x) / at.w;
      const cy = (py - at.y) / at.h;
      if (scale === null) return setZoom({ scale: null, x: cx, y: cy }, pane.id);
      // Keep the point under the pointer where it is.
      const x = cx - (px - pane.w / 2) / (full[0] * scale);
      const y = cy - (py - pane.h / 2) / (full[1] * scale);
      setZoom({ scale, x: Math.min(1, Math.max(0, x)), y: Math.min(1, Math.max(0, y)) }, pane.id);
    },
    [renderer],
  );

  const local = (e: { clientX: number; clientY: number }, p: Pane) => {
    const r = box.current?.getBoundingClientRect();
    return [(e.clientX - (r?.x ?? 0)) * size.k - p.x, (e.clientY - (r?.y ?? 0)) * size.k - p.y] as const;
  };
  const wheel = (e: React.WheelEvent, p: Pane) => {
    if (!renderer) return;
    const [x, y] = local(e, p);
    const now = place(p, renderer.fullOf(p)).scale;
    const fit = place({ ...p, zoom: { ...p.zoom, scale: null } }, renderer.fullOf(p)).scale;
    const next = now * Math.exp(-e.deltaY * 0.0022);
    zoomAt(p, x, y, next <= fit * 1.02 ? null : Math.min(8, Math.abs(next - 1) < 0.06 ? 1 : next));
  };
  const press = (e: React.PointerEvent, p: Pane) => {
    if (e.button !== 0 || !renderer) return;
    if (view === "compare") useStore.setState({ current: p.id });
    const el = e.currentTarget;
    const start = { x: e.clientX, y: e.clientY, z: p.zoom };
    let moved = false;
    el.setPointerCapture(e.pointerId);
    const full = renderer.fullOf(p);
    const move = (m: PointerEvent) => {
      const dx = (m.clientX - start.x) * size.k;
      const dy = (m.clientY - start.y) * size.k;
      if (!moved && Math.hypot(dx, dy) < 4) return;
      moved = true;
      if (start.z.scale === null) return;
      const clamp = (c: number, pane: number, whole: number) =>
        whole <= pane ? 0.5 : Math.min(1 - pane / 2 / whole, Math.max(pane / 2 / whole, c));
      const [w, h] = [full[0] * start.z.scale, full[1] * start.z.scale];
      setZoom(
        { scale: start.z.scale, x: clamp(start.z.x - dx / w, p.w, w), y: clamp(start.z.y - dy / h, p.h, h) },
        p.id,
      );
    };
    el.addEventListener("pointermove", move as EventListener);
    el.addEventListener(
      "pointerup",
      (u) => {
        el.removeEventListener("pointermove", move as EventListener);
        if (moved) return;
        const [x, y] = local(u as PointerEvent, p);
        zoomAt(p, x, y, start.z.scale === null ? 1 : null);
      },
      { once: true },
    );
  };

  const caption = (id: number) => {
    const f = frames[id];
    return (
      <>
        {f.pick !== 0 && (
          <span
            className="flex-none"
            style={{ color: f.pick === 1 ? "var(--mark-pick)" : "var(--mark-reject)" }}
            role="img"
            aria-label={f.pick === 1 ? "Picked" : "Rejected"}
          >
            <Icon name={f.pick === 1 ? "ring" : "cross"} size={18} />
          </span>
        )}
        <span className="narrow flex min-w-0">
          <Name>{f.name}</Name>
        </span>
        <Rated n={f.rating} />
        <Dot label={f.label} />
        {best.has(f.id) && (
          <span className="dim flex min-w-0 items-center gap-1" title="Sharpest of the burst">
            <Icon name="sharp" size={13} /> <span className="clip">Sharpest</span>
          </span>
        )}
      </>
    );
  };
  const zoomText = (p: Pane) =>
    states.get(p.id) !== "ready" ? "Loading full size" : `${Math.round((p.zoom.scale ?? 1) * 100)}%`;
  const single = view !== "compare" ? panes[0] : undefined;
  const dialog = useDialogOpen();
  const note = s.notes.length > 0 && !dialog;

  return (
    <div className="stagebox stagecol" data-testid="stage">
      <div className="relative min-h-0 flex-1" ref={box}>
        <canvas ref={canvas} />
        {broken && (
          <div className="stagemsg" role="alert">
            <Icon name="warn" />
            <p>{broken}</p>
          </div>
        )}
        {!broken &&
          panes.map((p, i) => {
            const b = boxes[i];
            const state = states.get(p.id) ?? "loading";
            const bad = !["ready", "soft", "loading"].includes(state);
            return (
              // biome-ignore lint/suspicious/noArrayIndexKey: a pane is a place on screen, not a frame
              <div key={`${i}-${ids.length}`}>
                <div
                  className="pane"
                  data-testid="pane"
                  data-state={bad ? "error" : state}
                  data-frame={p.id}
                  data-active={view === "compare" && p.id === current}
                  style={{
                    left: b.x,
                    top: b.y,
                    width: b.w,
                    height: b.h,
                    cursor: p.zoom.scale === null ? "zoom-in" : "grab",
                  }}
                  onWheel={(e) => wheel(e, p)}
                  onPointerDown={(e) => press(e, p)}
                >
                  {bad && (
                    <div className="stagemsg" role="alert">
                      <Icon name="warn" />
                      <p>{state}</p>
                    </div>
                  )}
                </div>
                {view === "compare" && (
                  <div
                    className="slip"
                    data-active={p.id === current}
                    style={{ left: b.x, top: b.y + b.h, width: b.w, height: SLIP }}
                  >
                    {caption(p.id)}
                    {p.zoom.scale !== null && <span className="zoomtag narrow">{zoomText(p)}</span>}
                  </div>
                )}
              </div>
            );
          })}
      </div>
      <div className="tray">
        {single && caption(single.id)}
        {view === "compare" && !note && <span className="dim fade">Comparing {ids.length} frames</span>}
        {dialog ? <span className="flex-1" /> : <Notes place="tray" />}
        {single && single.zoom.scale !== null && <span className="zoomtag narrow">{zoomText(single)}</span>}
        <div className="fade flex gap-0.5">
          {view === "compare" && (
            <>
              {[2, 3, 4].map((n) => (
                <Tip key={n} text={`${n} frames`} keys={`Alt+${n}`}>
                  <button
                    type="button"
                    className="btn icon"
                    aria-label={`Compare ${n} frames`}
                    aria-pressed={compare.length === n}
                    onClick={() => comparePanes(n)}
                  >
                    {n}
                  </button>
                </Tip>
              ))}
              <IconButton
                icon="link"
                label="Zoom and pan all frames together"
                keys="L"
                on={linked}
                onClick={() => toggle("linked")}
              />
            </>
          )}
          <Tip text="Fit or 100%" keys="Space">
            <button
              type="button"
              className="btn icon narrow"
              aria-label="1:1, fit or 100%"
              aria-pressed={panes.some((p) => p.zoom.scale !== null)}
              onClick={toggleZoom}
            >
              1:1
            </button>
          </Tip>
          <IconButton
            icon="peak"
            label="Focus peaking"
            keys="F"
            on={peaking}
            onClick={() => toggle("peaking")}
          />
          <IconButton
            icon="clip"
            label="Clipping warning, measured on the camera's preview"
            keys="J"
            on={clipping}
            onClick={() => toggle("clipping")}
          />
          <IconButton
            icon="folder"
            label="Show in Explorer"
            keys="Ctrl+R"
            onClick={() => current !== null && ipc.reveal(current).catch(fail)}
          />
        </div>
      </div>
    </div>
  );
}
