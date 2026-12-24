// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

import { useVirtualizer } from "@tanstack/react-virtual";
import { memo, useEffect, useLayoutEffect, useRef, useState } from "react";
import { Slider, Tip } from "../../components/ui/controls";
import { Icon } from "../../components/ui/Icon";
import { Dot, frameName, Name, Rated, Wax } from "../../components/ui/Marks";
import { Notes, useDialogOpen } from "../../components/ui/Notes";
import { gridShape } from "../../lib/commands";
import { type Frame, pixelUrl } from "../../lib/ipc";
import { changeView, go, show, toggleStack, useStore, viewOf } from "../../lib/store";

const Sheet = memo(function Sheet({
  f,
  gen,
  x,
  y,
  w,
  h,
  current,
  selected,
  best,
  stack,
}: {
  f: Frame;
  gen: number;
  x: number;
  y: number;
  w: number;
  h: number;
  current: boolean;
  selected: boolean;
  best: boolean;
  stack: number;
}) {
  return (
    <button
      type="button"
      role="option"
      tabIndex={-1}
      className="sheet"
      style={{ transform: `translate(${x}px,${y}px)`, width: w, height: h }}
      aria-current={current}
      aria-selected={current || selected}
      aria-label={frameName(f)}
      onClick={(e) => go(f.id, e.shiftKey ? "extend" : e.ctrlKey ? "toggle" : "one")}
      onContextMenu={() => !selected && go(f.id)}
      onDoubleClick={() => (stack > 1 ? toggleStack(f.id) : show("loupe"))}
    >
      <span className="pic" style={{ height: h - 34 }}>
        <span className={`hold ${f.pick === -1 ? "rejected" : ""}`}>
          {f.error && f.sharp === null ? (
            <span className="grid h-20 w-32 place-items-center" title={f.error}>
              <Icon name="warn" />
            </span>
          ) : (
            <img
              src={pixelUrl.thumb(gen, f.id)}
              alt=""
              decoding="async"
              draggable={false}
              style={{ maxHeight: h - 34 }}
            />
          )}
          <Wax f={f} />
          {stack > 1 && <span className="stackno">{stack}</span>}
        </span>
      </span>
      <span className="cap narrow">
        <Name>{f.name}</Name>
        {best && (
          <span title="Sharpest of the burst">
            <Icon name="sharp" size={12} />
          </span>
        )}
        <span className="flex-1" />
        <Rated n={f.rating} />
        <Dot label={f.label} />
      </span>
    </button>
  );
});

export function Grid() {
  const { order, frames, current, selected, generation, best, stacks } = useStore();
  const want = useStore((s) => viewOf(s).thumb);
  const dialog = useDialogOpen();
  const note = useStore((s) => s.notes.length > 0) && !dialog;
  const ref = useRef<HTMLDivElement>(null);
  const [width, setWidth] = useState(0);
  useLayoutEffect(() => {
    const el = ref.current;
    if (!el) return;
    const o = new ResizeObserver(() => setWidth(el.clientWidth));
    o.observe(el);
    return () => o.disconnect();
  }, []);
  const pad = 10;
  const columns = Math.max(1, Math.floor((width - pad * 2) / want));
  const w = (width - pad * 2) / columns;
  const h = Math.round(w * 0.7) + 34;
  gridShape.columns = columns;
  const v = useVirtualizer({
    count: Math.ceil(order.length / columns),
    getScrollElement: () => ref.current,
    estimateSize: () => h,
    overscan: 2,
    paddingStart: 8,
    paddingEnd: 12,
  });
  // biome-ignore lint/correctness/useExhaustiveDependencies: a new row height needs a new measure
  useEffect(() => v.measure(), [h]);
  const at = current === null ? -1 : order.indexOf(current);
  // biome-ignore lint/correctness/useExhaustiveDependencies: follow the current frame only when it or the layout moves
  useEffect(() => {
    if (at >= 0 && width) v.scrollToIndex(Math.floor(at / columns), { align: "auto" });
  }, [at, columns, h]);
  return (
    <div className="stagebox stagecol">
      <div className="relative min-h-0 flex-1">
        <div
          ref={ref}
          className="grid-scroll"
          role="listbox"
          aria-label="Contact sheet"
          aria-multiselectable="true"
          tabIndex={-1}
          onWheel={(e) =>
            e.ctrlKey &&
            changeView({
              thumb: Math.min(420, Math.max(130, Math.round(want * (e.deltaY < 0 ? 1.12 : 0.89)))),
            })
          }
        >
          <div className="relative" style={{ height: v.getTotalSize() }}>
            {width > 0 &&
              v.getVirtualItems().flatMap((r) =>
                order.slice(r.index * columns, (r.index + 1) * columns).map((id, i) => {
                  const f = frames[id];
                  return (
                    f && (
                      <Sheet
                        key={id}
                        f={f}
                        gen={generation}
                        x={pad + i * w}
                        y={r.start}
                        w={w}
                        h={h}
                        current={id === current}
                        selected={selected.has(id)}
                        best={best.has(id)}
                        stack={stacks.get(id) ?? 0}
                      />
                    )
                  );
                }),
              )}
          </div>
        </div>
      </div>
      <div className="tray">
        {(!note || selected.size > 1) && (
          <span className="dim flex-none">
            {selected.size > 1 ? `${selected.size} selected` : "Double-click a picture to see it large"}
          </span>
        )}
        {dialog ? <span className="flex-1" /> : <Notes place="tray" />}
        <Tip text="Size of pictures" keys="Ctrl+wheel">
          <div>
            <Slider
              className="w-32"
              value={[want]}
              min={130}
              max={420}
              labels={["Size of pictures"]}
              format={(n) => `${n} pixels`}
              onChange={([thumb]) => changeView({ thumb })}
            />
          </div>
        </Tip>
      </div>
    </div>
  );
}
