// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

import { useMemo, useState } from "react";
import { Dialog, Select, Slider, Switch } from "../../components/ui/controls";
import { Icon } from "../../components/ui/Icon";
import { Name } from "../../components/ui/Marks";
import { clock, day, plural, span } from "../../lib/format";
import { type Frame, message, pixelUrl } from "../../lib/ipc";
import { bodyOf } from "../../lib/order";
import { notify, openPanel, setClocks, useStore } from "../../lib/store";

export function Clocks() {
  const open = useStore((s) => s.panel === "clocks");
  return open ? <Form /> : null;
}

/** Camera bodies in the folder, the busiest first, with their timed frames in order. */
export function bodies(frames: Frame[]) {
  const m = new Map<string, Frame[]>();
  for (const f of frames) {
    if (f.shot.taken === null) continue;
    const l = m.get(bodyOf(f));
    if (l) l.push(f);
    else m.set(bodyOf(f), [f]);
  }
  const list = [...m].sort((a, b) => b[1].length - a[1].length);
  const same = (model: string | null) => list.filter(([, v]) => v[0].shot.model === model).length;
  return list.map(([id, v]) => {
    const { model, serial } = v[0].shot;
    const name = model ?? "Unnamed camera";
    return {
      id,
      name: same(model) > 1 ? `${name}, ${serial ? `no. ${serial.slice(-4)}` : "no number"}` : name,
      frames: v.sort((a, b) => (a.shot.taken ?? 0) - (b.shot.taken ?? 0)),
    };
  });
}
/** What the camera itself wrote down. */
const own = (f: Frame) => (f.shot.taken ?? 0) - f.clock;

function Form() {
  const { frames, selected, settings } = useStore();
  const list = useMemo(() => bodies(frames), [frames]);
  // Two frames selected on the contact sheet are taken as the pair.
  const start = useMemo(() => {
    const pair = [...selected].map((i) => frames[i]).filter((f) => f?.shot.taken !== null);
    const [a, b] = pair;
    const two = pair.length === 2 && bodyOf(a) !== bodyOf(b);
    const main = list[0]?.id ?? "";
    const other = two ? [a, b].find((f) => bodyOf(f) !== main) : undefined;
    const second = other ? bodyOf(other) : (list[1]?.id ?? "");
    const at = (id: string) => {
      const l = list.find((x) => x.id === id)?.frames ?? [];
      const f = two ? pair.find((x) => bodyOf(x) === id) : undefined;
      return f ? l.indexOf(f) : 0;
    };
    return { second, a: at(main), b: at(second) };
  }, [frames, selected, list]);
  const [second, setSecond] = useState(start.second);
  const [a, setA] = useState(start.a);
  const [b, setB] = useState(start.b);
  const [write, setWrite] = useState(settings.writeSidecars);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const main = list[0];
  const other = list.find((x) => x.id === second);
  const now = Object.fromEntries(list.map((x) => [x.id, x.frames[0].clock]));

  const apply = async (ms: number) => {
    if (!other) return;
    setBusy(true);
    setError("");
    try {
      const n = await setClocks({ ...now, [other.id]: ms }, write);
      openPanel(null);
      notify(
        ms
          ? `${plural(n, "photo")} from the ${other.name} moved in time.`
          : `${other.name} is back on its own time.`,
      );
    } catch (e) {
      setError(message(e));
    } finally {
      setBusy(false);
    }
  };

  if (!main || !other)
    return (
      <Dialog
        open
        onClose={() => openPanel(null)}
        title="Match camera clocks"
        width={520}
        footer={
          <button type="button" className="btn go" onClick={() => openPanel(null)}>
            Close
          </button>
        }
      >
        <p>
          All photos with a time in this folder come from one camera. This is for shoots with two or more
          cameras whose clocks do not agree.
        </p>
      </Dialog>
    );
  const fa = main.frames[Math.min(a, main.frames.length - 1)];
  const fb = other.frames[Math.min(b, other.frames.length - 1)];
  const ms = (fa.shot.taken ?? 0) - own(fb);
  return (
    <Dialog
      open
      onClose={busy ? undefined : () => openPanel(null)}
      title="Match camera clocks"
      width={760}
      footer={
        <>
          {error && (
            <p className="problem mr-auto min-w-0" role="alert">
              <Icon name="warn" />
              {error}
            </p>
          )}
          {now[other.id] !== 0 && (
            <button type="button" className="btn" disabled={busy} onClick={() => apply(0)}>
              Back to its own time
            </button>
          )}
          <button type="button" className="btn" disabled={busy} onClick={() => openPanel(null)}>
            Cancel
          </button>
          <button type="button" className="btn go" disabled={busy} aria-busy={busy} onClick={() => apply(ms)}>
            Match {plural(other.frames.length, "photo")}
          </button>
        </>
      }
    >
      <div className="grid gap-4">
        <p className="dim max-w-[72ch]">
          Find one moment that both cameras caught, such as the first kiss. The second camera is moved so the
          two photos happen together, and the whole day falls into order.
        </p>
        <div className="grid grid-cols-2 gap-5">
          <Side
            title={<strong className="font-semibold">{main.name}</strong>}
            f={fa}
            at={a}
            all={main.frames}
            onAt={setA}
          />
          <Side
            title={
              list.length > 2 ? (
                <Select
                  label="Camera to move"
                  className="w-full"
                  value={second}
                  onChange={(v) => {
                    setSecond(v);
                    setB(0);
                  }}
                  choices={list.slice(1).map((x) => ({ value: x.id, label: x.name }))}
                />
              ) : (
                <strong className="font-semibold">{other.name}</strong>
              )
            }
            f={fb}
            at={b}
            all={other.frames}
            onAt={setB}
          />
        </div>
        <p data-testid="offset" aria-live="polite">
          {Math.abs(ms) < 1000
            ? "These two clocks agree at this moment."
            : `The ${other.name} clock is ${span(Math.abs(ms))} ${ms > 0 ? "behind" : "ahead"}.`}
        </p>
        <div className="flex items-start gap-3">
          <Switch
            id="c-write"
            label="Write the corrected time into the XMP files"
            checked={write && settings.writeSidecars}
            disabled={!settings.writeSidecars}
            onChange={setWrite}
          />
          <label htmlFor="c-write">
            Write the corrected time into the XMP files
            <span className="dim block max-w-[64ch]">
              {settings.writeSidecars
                ? "For apps that read XMP sidecars with RAW files. The photos themselves are never changed."
                : "Writing XMP files is switched off in Settings."}
            </span>
          </label>
        </div>
      </div>
    </Dialog>
  );
}

function Side({
  title,
  f,
  at,
  all,
  onAt,
}: {
  title: React.ReactNode;
  f: Frame;
  at: number;
  all: Frame[];
  onAt: (n: number) => void;
}) {
  const gen = useStore((s) => s.generation);
  const step = (n: number) => onAt(Math.min(all.length - 1, Math.max(0, at + n)));
  return (
    <div className="grid min-w-0 gap-2">
      <div className="flex h-7 items-center">{title}</div>
      <div className="clockpic">
        <img src={pixelUrl.thumb(gen, f.id)} alt={f.name} draggable={false} />
      </div>
      <div className="narrow flex justify-between gap-3">
        <Name>{f.name}</Name>
        <span className="dim flex-none">
          {day(own(f))}, {clock(own(f))}
        </span>
      </div>
      <div className="flex items-center gap-1">
        <button
          type="button"
          className="btn icon"
          aria-label="Earlier photo"
          disabled={at === 0}
          onClick={() => step(-1)}
        >
          <Icon name="left" />
        </button>
        <Slider
          className="min-w-0 flex-1"
          value={[at]}
          min={0}
          max={Math.max(1, all.length - 1)}
          labels={["Photo"]}
          format={(n) => all[n]?.name ?? ""}
          onChange={([n]) => onAt(Math.min(all.length - 1, n))}
        />
        <button
          type="button"
          className="btn icon"
          aria-label="Later photo"
          disabled={at >= all.length - 1}
          onClick={() => step(1)}
        >
          <Icon name="right" />
        </button>
      </div>
    </div>
  );
}
