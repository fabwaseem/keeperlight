// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

import { useMemo } from "react";
import { IconButton, Select, Slider, Tip } from "../../components/ui/controls";
import { Icon } from "../../components/ui/Icon";
import { labelCss, StarPicker } from "../../components/ui/Marks";
import { day, dayTime, hourMinute, num, plural } from "../../lib/format";
import type { Pick } from "../../lib/ipc";
import { isFiltered, LABELS, missedMoments, NO_FILTER } from "../../lib/order";
import { changeView, setFilter, useStore, viewOf } from "../../lib/store";

const PICKS: { value: Pick; icon: "ring" | "none" | "cross"; label: string }[] = [
  { value: 1, icon: "ring", label: "Picked" },
  { value: 0, icon: "none", label: "Unmarked" },
  { value: -1, icon: "cross", label: "Rejected" },
];
const flip = <T,>(l: T[], v: T) => (l.includes(v) ? l.filter((x) => x !== v) : [...l, v]);

export function FilterBar() {
  const { filter, frames, groups } = useStore();
  const settings = useStore((s) => s.settings);
  const v = viewOf({ settings });
  const { cameras, lenses, times } = useMemo(() => {
    const c = new Set<string>();
    const l = new Set<string>();
    const t: number[] = [];
    for (const f of frames) {
      if (f.shot.model) c.add(f.shot.model);
      if (f.shot.lens) l.add(f.shot.lens);
      if (f.shot.taken !== null) t.push(f.shot.taken);
    }
    return { cameras: [...c].sort(), lenses: [...l].sort(), times: t.sort((a, b) => a - b) };
  }, [frames]);
  const list = (all: string, items: string[]) => [
    { value: "", label: all },
    ...items.map((i) => ({ value: i, label: i })),
  ];
  return (
    <div className="bar" role="toolbar" aria-label="Filter">
      <span className="dim only-wide pl-1">Show</span>
      <div className="flex">
        {PICKS.map((p) => (
          <IconButton
            key={p.value}
            icon={p.icon}
            label={`Only ${p.label.toLowerCase()}`}
            on={filter.picks.includes(p.value)}
            onClick={() => setFilter({ picks: flip(filter.picks, p.value) })}
          />
        ))}
      </div>
      <Tip text={filter.stars ? `${filter.stars} stars or more` : "Minimum stars"}>
        <span>
          <StarPicker label="Minimum stars" value={filter.stars} onChange={(stars) => setFilter({ stars })} />
        </span>
      </Tip>
      <div className="flex">
        {LABELS.map((l) => (
          <Tip key={l} text={`${l} label`}>
            <button
              type="button"
              className="swatch"
              style={{ "--c": labelCss(l) } as React.CSSProperties}
              aria-label={`${l} label`}
              aria-pressed={filter.labels.includes(l)}
              onClick={() => setFilter({ labels: flip(filter.labels, l) })}
            />
          </Tip>
        ))}
      </div>
      <Missed />
      {cameras.length > 1 && (
        <Select
          release
          label="Camera"
          className="w-32 !min-w-[88px] shrink"
          value={filter.camera}
          onChange={(camera) => setFilter({ camera })}
          choices={list("Camera", cameras)}
        />
      )}
      {lenses.length > 1 && (
        <Select
          release
          label="Lens"
          className="w-32 !min-w-[66px] shrink"
          value={filter.lens}
          onChange={(lens) => setFilter({ lens })}
          choices={list("Lens", lenses)}
        />
      )}
      <TimeRange times={times} />
      <input
        id="filter-text"
        className="field !w-32 !min-w-20 shrink"
        type="search"
        placeholder="Name"
        aria-label="File name"
        value={filter.text}
        onChange={(e) => setFilter({ text: e.target.value })}
      />
      {isFiltered(filter) && (
        <button type="button" className="btn" onClick={() => setFilter(NO_FILTER)}>
          Clear
        </button>
      )}
      <span className="flex-1" />
      <Tip
        text={
          groups.length
            ? `Show each of the ${plural(groups.length, "burst")} as one frame`
            : "No bursts found yet"
        }
        keys="S"
      >
        <button
          type="button"
          className="btn"
          aria-label="Stack"
          aria-pressed={v.stacked}
          onClick={() => changeView({ stacked: !v.stacked })}
        >
          <Icon name="stack" /> <span className="not-small">Stack</span>
        </button>
      </Tip>
      <Select
        release
        label="Sort"
        className="w-28 flex-none"
        value={v.sort}
        onChange={(sort) => changeView({ sort })}
        choices={[
          { value: "time", label: "By time" },
          { value: "name", label: "By name" },
          { value: "rating", label: "By rating" },
        ]}
      />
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

/** The last check before delivery: moments nobody kept anything from. */
function Missed() {
  const { frames, filter } = useStore();
  const n = useMemo(() => missedMoments(frames).length, [frames]);
  return (
    <Tip
      text={
        n
          ? `Only the ${plural(n, "moment")} without a pick or star. A moment is a run of photos with no pause over 30 seconds.`
          : "Every moment has a pick or star, or was rejected as a whole"
      }
      keys="M"
    >
      <button
        type="button"
        className="btn"
        data-testid="missed"
        aria-pressed={filter.missed}
        onClick={() => setFilter({ missed: !filter.missed })}
      >
        <Icon name="clock" /> No pick <span className="narrow">{num(n)}</span>
      </button>
    </Tip>
  );
}

const BINS = 48;
/** The shoot as a strip of bars; drag the ends to keep only part of the day. */
function TimeRange({ times }: { times: number[] }) {
  const { from, to } = useStore((s) => s.filter);
  const min = times[0] ?? 0;
  const max = times[times.length - 1] ?? 0;
  const bars = useMemo(() => {
    const b = new Array<number>(BINS).fill(0);
    for (const t of times) b[Math.min(BINS - 1, Math.floor(((t - min) / Math.max(1, max - min)) * BINS))]++;
    const top = Math.max(1, ...b);
    return b.map((n) => (n ? 0.2 + 0.8 * Math.sqrt(n / top) : 0));
  }, [times, min, max]);
  if (times.length < 2 || max - min < 1000) return null;
  const a = from ?? min;
  const b = to ?? max;
  const say = (t: number) => (day(min) === day(max) ? hourMinute(t) : dayTime(t));
  return (
    <Tip text={`Taken ${say(a)} to ${say(b)}`}>
      <div className="relative h-7 w-40 min-w-20 shrink">
        <svg
          className="absolute inset-x-1.5 top-0 h-7"
          style={{ width: "calc(100% - 12px)" }}
          viewBox={`0 0 ${BINS} 20`}
          preserveAspectRatio="none"
          aria-hidden="true"
        >
          {bars.map((h, i) => {
            const t = min + ((i + 0.5) / BINS) * (max - min);
            return (
              <rect
                // biome-ignore lint/suspicious/noArrayIndexKey: fixed number of bars
                key={i}
                x={i + 0.1}
                width={0.8}
                y={17 - h * 15}
                height={h * 15}
                fill={t >= a && t <= b ? "var(--dim)" : "var(--line)"}
              />
            );
          })}
        </svg>
        <Slider
          className="absolute inset-x-1.5 top-0"
          value={[a, b]}
          min={min}
          max={max}
          step={1000}
          labels={["Taken from", "Taken until"]}
          format={say}
          onChange={([x, y]) => setFilter({ from: x <= min ? null : x, to: y >= max ? null : y })}
        />
      </div>
    </Tip>
  );
}
