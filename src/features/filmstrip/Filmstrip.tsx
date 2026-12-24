// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

import { useVirtualizer } from "@tanstack/react-virtual";
import { memo, useEffect, useMemo, useRef } from "react";
import { Icon } from "../../components/ui/Icon";
import { Dot, frameName, Name, Rated, Wax } from "../../components/ui/Marks";
import { type Frame, pixelUrl } from "../../lib/ipc";
import { momentAt, proposed } from "../../lib/shortlist";
import { changeView, go, show, useStore, viewOf } from "../../lib/store";

const Cell = memo(function Cell({
  f,
  gen,
  x,
  w,
  current,
  selected,
  best,
  stack,
  tie,
  out,
}: {
  f: Frame;
  gen: number;
  x: number;
  w: number;
  current: boolean;
  selected: boolean;
  best: boolean;
  stack: number;
  tie: string;
  out: boolean;
}) {
  return (
    <button
      type="button"
      role="option"
      tabIndex={-1}
      className="cell"
      data-out={out}
      style={{ left: x, width: w }}
      aria-current={current}
      aria-selected={current || selected}
      aria-label={frameName(f)}
      onClick={(e) => go(f.id, e.shiftKey ? "extend" : e.ctrlKey ? "toggle" : "one")}
      onContextMenu={() => !selected && go(f.id)}
      onDoubleClick={() => show("loupe")}
    >
      <span className="no narrow">
        <Name tail={5}>{f.name.replace(/\.[^.]+$/, "")}</Name>
        {best && (
          <span title="Sharpest of the burst">
            <Icon name="sharp" size={11} />
          </span>
        )}
        <Rated n={f.rating} />
        <Dot label={f.label} />
      </span>
      <span className={`pic ${f.pick === -1 ? "rejected" : ""}`}>
        {f.error && f.sharp === null ? (
          <Icon name="warn" />
        ) : (
          <img src={pixelUrl.thumb(gen, f.id)} alt="" decoding="async" draggable={false} />
        )}
        <Wax f={f} />
        {stack > 1 && <span className="stackno">{stack}</span>}
      </span>
      {tie && <span className={`tie ${tie}`} />}
    </button>
  );
});

export function Filmstrip() {
  const day = useStore((s) => (s.view === "day" ? s.shortlist : null));
  const { order: all, frames, current, selected, generation, best, stacks, groupOf } = useStore();
  // Beside the shortlist it shows the whole moment, so what was left out stays in sight.
  const order = useMemo(
    () => (day ? (day.moments[momentAt(day.moments, current)]?.ids ?? []) : all),
    [day, current, all],
  );
  const inList = useMemo(() => new Set(proposed(day)), [day]);
  const height = useStore((s) => viewOf(s).strip);
  const stacked = useStore((s) => viewOf(s).stacked);
  const ref = useRef<HTMLDivElement>(null);
  const cell = Math.round((height - 44) * 1.5) + 8;
  const v = useVirtualizer({
    count: order.length,
    horizontal: true,
    getScrollElement: () => ref.current,
    estimateSize: () => cell,
    overscan: 6,
  });
  // biome-ignore lint/correctness/useExhaustiveDependencies: a new cell width needs a new measure
  useEffect(() => v.measure(), [cell]);
  const at = current === null ? -1 : order.indexOf(current);
  // biome-ignore lint/correctness/useExhaustiveDependencies: keep the current frame centred when anything moves it
  useEffect(() => {
    if (at >= 0) v.scrollToIndex(at, { align: "center" });
  }, [at, cell, order]);
  const drag = (e: React.PointerEvent) => {
    const y = e.clientY;
    const el = e.currentTarget;
    el.setPointerCapture(e.pointerId);
    const move = (m: PointerEvent) =>
      changeView({ strip: Math.round(Math.min(260, Math.max(92, height + y - m.clientY))) });
    el.addEventListener("pointermove", move as EventListener);
    el.addEventListener("pointerup", () => el.removeEventListener("pointermove", move as EventListener), {
      once: true,
    });
  };
  return (
    <div className="film halffade" style={{ height }}>
      <div className="handle" onPointerDown={drag} />
      <div
        className="track"
        ref={ref}
        role="listbox"
        aria-label={day ? "All frames of this moment" : "Filmstrip"}
        tabIndex={-1}
        onWheel={(e) => {
          if (ref.current) ref.current.scrollLeft += e.deltaY + e.deltaX;
        }}
      >
        <div className="run" style={{ width: v.getTotalSize() }}>
          <i className="sprockets" style={{ top: 2 }} />
          <i className="sprockets" style={{ bottom: 3 }} />
          {v.getVirtualItems().map((i) => {
            const f = frames[order[i.index]];
            if (!f) return null;
            const g = stacked ? undefined : groupOf.get(f.id);
            const same = (n: number) =>
              g !== undefined && order[n] !== undefined && groupOf.get(order[n]) === g;
            const [p, n] = [same(i.index - 1), same(i.index + 1)];
            const tie = !p && !n ? "" : !p ? "first" : !n ? "last" : "mid";
            return (
              <Cell
                key={f.id}
                f={f}
                gen={generation}
                x={i.start}
                w={i.size}
                current={i.index === at}
                selected={selected.has(f.id)}
                best={best.has(f.id)}
                stack={stacks.get(f.id) ?? 0}
                tie={tie}
                out={!!day && !inList.has(f.id)}
              />
            );
          })}
        </div>
      </div>
    </div>
  );
}
