// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

import { useVirtualizer } from "@tanstack/react-virtual";
import { memo, useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import { IconButton, Slider, Tip } from "../../components/ui/controls";
import { Icon } from "../../components/ui/Icon";
import { Name, pickName, Rated, Wax } from "../../components/ui/Marks";
import { Notes, useDialogOpen } from "../../components/ui/Notes";
import { day, dayTime, hourMinute, num, plural, roughly, span } from "../../lib/format";
import { type Chosen, type Frame, ipc, type Moment, pixelUrl } from "../../lib/ipc";
import {
  type Missing,
  momentAt,
  type Quiet,
  reason,
  rows,
  type Strip,
  stripWidth,
} from "../../lib/shortlist";
import {
  changeView,
  pickShortlist,
  refreshShortlist,
  scanFaces,
  setWant,
  show,
  useStore,
  viewOf,
} from "../../lib/store";

/** How many, and what to do with them. Takes the place of the filter bar. */
export function DayBar() {
  const s = useStore();
  const p = s.shortlist;
  const v = viewOf(s);
  const [text, setText] = useState<string | null>(null);
  if (!p) return <div className="bar" />;
  const low = Math.max(1, p.yours);
  const high = Math.max(low + 1, p.most);
  const fresh = p.chosen - p.yours;
  const covered = p.moments.filter((m) => m.chosen.length).length;
  const type = (t: string) => {
    const n = Number.parseInt(t, 10);
    if (n > 0) setWant(Math.min(high, Math.max(low, n)));
    setText(null);
  };
  return (
    <div className="bar" role="toolbar" aria-label="Shortlist">
      <label htmlFor="want" className="pl-1">
        Keep about
      </label>
      <input
        id="want"
        className="field !w-16 flex-none text-right"
        inputMode="numeric"
        value={text ?? num(s.left ? s.want : p.chosen)}
        onFocus={(e) => {
          setText(String(s.left ? s.want : p.chosen));
          const el = e.currentTarget;
          // WebView2 focuses a field it selects, so never after the user has left it.
          requestAnimationFrame(() => document.activeElement === el && el.select());
        }}
        onChange={(e) => setText(e.target.value.replace(/\D/g, "").slice(0, 6))}
        onBlur={(e) => text !== null && type(e.target.value)}
        onKeyDown={(e) => {
          if (e.key === "Enter") e.currentTarget.blur();
          if (e.key === "Escape") {
            setText(null);
            e.currentTarget.value = "";
            e.currentTarget.blur();
          }
        }}
      />
      <span className="dim flex-none">of {num(s.frames.length)}</span>
      <Slider
        className="w-44 min-w-24 shrink"
        value={[Math.min(high, Math.max(low, s.want))]}
        min={low}
        max={high}
        labels={["Frames to keep"]}
        format={(n) => plural(n, "frame")}
        onChange={([n]) => setWant(n)}
      />
      <span className="dim narrow clip" data-testid="covered">
        {s.left
          ? `${num(p.moments.filter((m) => !m.looking).length)} of ${plural(p.moments.length, "moment")} looked at`
          : covered === p.moments.length
            ? `All ${plural(covered, "moment")} covered`
            : `${num(covered)} of ${plural(p.moments.length, "moment")} covered`}
      </span>
      <span className="flex-1" />
      <Scan />
      <Tip
        text={
          s.left
            ? "Ready when every frame was looked at"
            : "Adds a pick to each frame on the shortlist. Rejects nothing."
        }
        keys="Ctrl+Enter"
      >
        <button type="button" className="btn go" disabled={!fresh || !!s.left} onClick={pickShortlist}>
          {fresh ? `Pick ${p.yours ? `the other ${num(fresh)}` : `these ${num(fresh)}`}` : "All picked"}
        </button>
      </Tip>
      <IconButton
        icon="info"
        label="Info panel"
        keys="I"
        on={v.info}
        onClick={() => changeView({ info: !v.info })}
      />
    </div>
  );
}

/** Faces are looked for once per folder, in the background, and kept. */
function Scan() {
  const scan = useStore((s) => s.scan);
  if (scan.running)
    return (
      <span className="flex min-w-0 items-center gap-1">
        <span className="dim narrow clip" role="status" data-testid="scan">
          Checking eyes and focus, {num(scan.done)} of {num(scan.total)}
        </span>
        <button type="button" className="btn" onClick={() => ipc.stopScan()}>
          Pause
        </button>
      </span>
    );
  if (scan.total && scan.done < scan.total)
    return (
      <Tip text={`${plural(scan.total - scan.done, "frame")} not checked yet`}>
        <button type="button" className="btn line" onClick={scanFaces}>
          Go on checking eyes
        </button>
      </Tip>
    );
  return null;
}

const FRAME = 172;
const PICTURE = 110;
const ROW = 24 + PICTURE + 50 + 14;

export function Day() {
  const s = useStore();
  const { shortlist: p, frames, current, generation } = s;
  const ok = s.grouped;
  const box = useRef<HTMLDivElement>(null);
  const [width, setWidth] = useState(0);
  useLayoutEffect(() => {
    const el = box.current;
    if (!el) return;
    const o = new ResizeObserver(() => setWidth(el.clientWidth));
    o.observe(el);
    return () => o.disconnect();
  }, []);
  // biome-ignore lint/correctness/useExhaustiveDependencies: a new folder starts again
  useEffect(() => {
    if (ok) refreshShortlist();
    // Bursts first, then faces: together they would only slow each other down.
    if (ok && !s.left) scanFaces();
  }, [ok, !s.left, generation]);

  const list = useMemo(() => (p ? rows(p, Math.max(FRAME, width - 28), FRAME) : []), [p, width]);
  const two = useMemo(() => {
    const t = p?.moments.filter((m) => m.from !== null) ?? [];
    return t.length > 1 && day(t[0].from ?? 0) !== day(t[t.length - 1].from ?? 0);
  }, [p]);
  const size = (i: number) => (list[i].kind === "gap" ? 40 : ROW);
  const v = useVirtualizer({
    count: list.length,
    getScrollElement: () => box.current,
    estimateSize: size,
    overscan: 3,
    paddingStart: 12,
    paddingEnd: 16,
  });
  // biome-ignore lint/correctness/useExhaustiveDependencies: strips and gaps have different heights
  useEffect(() => v.measure(), [list]);
  const find = (f: (x: Strip) => boolean) =>
    list.findIndex((r) => r.kind === "strips" && r.items.some((x) => "part" in x && f(x)));
  const at = find((x) => x.part.some((c) => c.id === current));
  const here = p?.moments[momentAt(p.moments, current)];
  const inside = at >= 0 ? at : find((x) => x.moment === here);
  // biome-ignore lint/correctness/useExhaustiveDependencies: follow the current frame only when it or the layout moves
  useEffect(() => {
    if (inside >= 0 && width) v.scrollToIndex(inside, { align: "auto" });
  }, [inside, width, current]);
  const dialog = useDialogOpen();
  const f = current === null ? null : frames[current];
  const mine = p?.moments.flatMap((m) => m.chosen).find((c) => c.id === current);

  return (
    <div className="stagebox stagecol" data-testid="day">
      <div className="relative min-h-0 flex-1">
        <div ref={box} className="grid-scroll" role="listbox" aria-label="Shortlist" tabIndex={-1}>
          {ok && p && (
            <div className="relative" style={{ height: v.getTotalSize() }}>
              {width > 0 &&
                v.getVirtualItems().map((i) => {
                  const r = list[i.index];
                  if (!r) return null;
                  return (
                    <div key={i.key} className="dayrow" style={{ top: i.start, height: i.size }}>
                      {r.kind === "gap" ? (
                        <GapRow gap={r.gap} frames={frames} />
                      ) : (
                        r.items.map((x) =>
                          !("part" in x) ? (
                            <Pause key={x.from} gap={x} />
                          ) : (
                            <div
                              key={`${x.at}-${x.part[0]?.id}`}
                              className="moment"
                              style={{ width: stripWidth(x.part.length, FRAME) }}
                            >
                              <When s={x} two={two} />
                              {x.part.length ? (
                                <div className="cut">
                                  <i className="sprockets" style={{ top: 3 }} />
                                  <i className="sprockets" style={{ bottom: 3 }} />
                                  {x.part.map((c) => (
                                    <Shot
                                      key={c.id}
                                      c={c}
                                      f={frames[c.id]}
                                      gen={generation}
                                      current={c.id === current}
                                    />
                                  ))}
                                </div>
                              ) : (
                                <Empty m={x.moment} frames={frames} here={x.moment === here} />
                              )}
                            </div>
                          ),
                        )
                      )}
                    </div>
                  );
                })}
            </div>
          )}
          {!(ok && p) && (
            <div className="stagemsg">
              <h2>Getting to know this shoot</h2>
              <p className="dim">
                Reading the times of all photos: {num(s.read.done)} of {num(s.frames.length)} so far. You can
                go on culling meanwhile.
              </p>
              <button type="button" className="btn line" onClick={() => show("loupe")}>
                Go on culling
              </button>
            </div>
          )}
        </div>
      </div>
      <div className="tray">
        {f && (
          <>
            <span className="narrow flex min-w-0">
              <Name>{f.name}</Name>
            </span>
            <Rated n={f.rating} />
          </>
        )}
        {(!s.notes.length || dialog) && f && ok && p && (
          <span className="dim clip fade">
            {mine
              ? `${reason(mine, f) || "The only frame of this scene"}${mine.of > 1 ? `, chosen from ${mine.of}` : ""}. P keeps it, X shows the next best.`
              : f.pick === -1
                ? "Rejected, so it is never proposed."
                : "Not on the shortlist. P puts it there."}
          </span>
        )}
        {dialog ? <span className="flex-1" /> : <Notes place="tray" />}
      </div>
    </div>
  );
}

function When({ s: { moment: m, part, more }, two }: { s: Strip; two: boolean }) {
  if (more) return <p className="when" />;
  const say = two ? dayTime : hourMinute;
  const long = m.from !== null && m.to !== null ? Math.round((m.to - m.from) / 60_000) * 60_000 : 0;
  return (
    <p className="when">
      <b>{m.from === null ? "No time" : say(m.from)}</b>
      <span className="narrow clip">
        {num(m.chosen.length)} of {plural(m.ids.length, "frame")}
        {part.length > 1 && long > 0 && `, ${span(long)}`}
      </span>
    </p>
  );
}

const Shot = memo(function Shot({
  c,
  f,
  gen,
  current,
}: {
  c: Chosen;
  f: Frame;
  gen: number;
  current: boolean;
}) {
  const why = reason(c, f);
  const stem = f.name.replace(/\.[^.]+$/, "");
  const go = () => useStore.setState({ current: f.id });
  return (
    <button
      type="button"
      role="option"
      tabIndex={-1}
      className="shot"
      style={{ width: FRAME }}
      data-frame={f.id}
      aria-current={current}
      aria-selected={current}
      aria-label={[
        // Starts with the words on the film, so voice control can name them.
        [stem, why, c.of > 1 && `1 of ${c.of}`].filter(Boolean).join(" "),
        pickName(f.pick),
        f.rating ? `${f.rating} stars` : "",
        f.label && `${f.label} label`,
      ]
        .filter(Boolean)
        .join(", ")}
      onClick={go}
      onContextMenu={go}
      onDoubleClick={() => {
        go();
        show("loupe");
      }}
    >
      <span className="edge narrow">
        <Name tail={5}>{stem}</Name>
        <Rated n={f.rating} />
      </span>{" "}
      <span className="pic" style={{ height: PICTURE }}>
        <img src={pixelUrl.thumb(gen, f.id)} alt="" decoding="async" draggable={false} />
        <Wax f={f} />
      </span>
      <span className="edge narrow" data-warn={c.why === "eyesClosed"}>
        <span className="clip">{why}</span>{" "}
        {c.of > 1 && <span className="ml-auto flex-none">1 of {c.of}</span>}
      </span>
    </button>
  );
});

function Empty({ m, frames, here }: { m: Moment; frames: Frame[]; here: boolean }) {
  const rejected = m.ids.every((i) => frames[i].pick === -1);
  const broken = m.ids.every((i) => frames[i].error);
  return (
    <button
      type="button"
      tabIndex={-1}
      className="nothing"
      data-here={here}
      onClick={() => useStore.setState({ current: m.ids[0] })}
    >
      {rejected
        ? "You rejected everything here"
        : broken
          ? "These files cannot be read"
          : m.looking
            ? "Still looking at these"
            : "Left out. Keep more, or pick from the film below"}
    </button>
  );
}

/** Nothing shot for a while: often a drive or dinner, sometimes a camera forgotten. */
const Pause = ({ gap: g }: { gap: Quiet }) => (
  <p className="pause">
    <span className="sr-only">Nothing shot for </span>
    <b>{roughly(g.to - g.from)}</b>
    <span className="narrow" aria-hidden="true">
      nothing shot
    </span>
  </p>
);

/** Numbers missing from a camera's run. */
function GapRow({ gap: g, frames }: { gap: Missing; frames: Frame[] }) {
  const a = frames[g.after];
  const stem = a.name.replace(/\.[^.]+$/, "");
  const lead = stem.replace(/\d+$/, "");
  const digits = stem.length - lead.length;
  const name = (n: number) => lead + String(n).padStart(digits, "0");
  return (
    <div className="gap" data-warn="true">
      <Icon name="warn" />
      <p>
        {num(g.last - g.first + 1)} file numbers are missing: {name(g.first)} to {name(g.last)}. Is a card not
        copied yet?
      </p>
    </div>
  );
}
