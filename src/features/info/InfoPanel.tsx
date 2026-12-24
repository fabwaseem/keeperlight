// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

import { useEffect, useRef, useState } from "react";
import { Menu, MenuItem, MenuRule, Tip } from "../../components/ui/controls";
import { Icon } from "../../components/ui/Icon";
import { labelCss, Name, StarPicker } from "../../components/ui/Marks";
import { bytes, clock, day, plural, shutter, span } from "../../lib/format";
import { type Face, type Fields, type Frame, type Histogram, ipc, message, pixelUrl } from "../../lib/ipc";
import { LABELS, labelColour } from "../../lib/order";
import {
  changeView,
  fail,
  keepBest,
  loadFaces,
  lookAt,
  notify,
  openSettings,
  saveFields,
  setLabel,
  setPick,
  show,
  targets,
  undo,
  useStore,
  viewOf,
} from "../../lib/store";
import { FIELD_NAMES, fromText, isBlank, loadTemplates, type Template, toText } from "../../lib/templates";

export function InfoPanel() {
  const { frames, current, sidecarErrors, view } = useStore();
  const width = useStore((s) => viewOf(s).infoWidth);
  const f = current === null ? null : frames[current];
  const drag = (e: React.PointerEvent) => {
    const x = e.clientX;
    const el = e.currentTarget;
    el.setPointerCapture(e.pointerId);
    const move = (m: PointerEvent) =>
      changeView({ infoWidth: Math.round(Math.min(440, Math.max(272, width + x - m.clientX))) });
    el.addEventListener("pointermove", move as EventListener);
    el.addEventListener("pointerup", () => el.removeEventListener("pointermove", move as EventListener), {
      once: true,
    });
  };
  if (!f) return null;
  // The stage already explains a frame it cannot show; the contact sheet has no room to.
  const problem = sidecarErrors.get(f.id) ?? (view === "grid" ? f.error : null);
  return (
    <aside className="side fade" style={{ width }} aria-label="Info">
      <div className="absolute inset-y-0 left-0 z-10 w-1 cursor-ew-resize" onPointerDown={drag} />
      {problem && (
        <section>
          <p className="problem" role="alert">
            <Icon name="warn" />
            <span>{problem}</span>
          </p>
        </section>
      )}
      <Marks f={f} />
      <HistogramView id={f.id} />
      <Facts f={f} />
      {view !== "faces" && <FaceList id={f.id} />}
      <Caption key={f.id} f={f} />
    </aside>
  );
}

/** The mouse way to mark, and the place where new users learn the keys. */
function Marks({ f }: { f: Frame }) {
  const n = useStore((s) => (s.view === "compare" ? 1 : s.selected.size));
  const burst = useStore((s) => s.groupOf.has(f.id));
  return (
    <section className="marks">
      {n > 1 ? <p>{n} frames selected</p> : <Name>{f.name}</Name>}
      <div className="grid grid-cols-2 gap-1.5">
        <button
          type="button"
          className="btn line pickbtn"
          aria-pressed={f.pick === 1}
          onClick={() => setPick(1)}
        >
          <Icon name="ring" /> Pick <kbd>P</kbd>
        </button>
        <button
          type="button"
          className="btn line rejbtn"
          aria-pressed={f.pick === -1}
          onClick={() => setPick(-1)}
        >
          <Icon name="cross" /> Reject <kbd>X</kbd>
        </button>
      </div>
      <div className="-mx-1.5 flex items-center justify-between">
        <Tip text="Stars" keys="0 to 5">
          <span>
            <StarPicker value={f.rating} />
          </span>
        </Tip>
        <div className="flex">
          {LABELS.map((l, i) => (
            <Tip key={l} text={`${l} label`} keys={["6", "7", "8", "9", "-"][i]}>
              <button
                type="button"
                className="swatch"
                style={{ "--c": labelCss(l) } as React.CSSProperties}
                aria-label={`Set ${l} label`}
                aria-pressed={labelColour(f.label) === l}
                onClick={() => setLabel(l)}
              />
            </Tip>
          ))}
        </div>
      </div>
      {burst && (
        <button type="button" className="btn dim -mx-2 !justify-start !px-2" onClick={keepBest}>
          Keep this, reject the rest <kbd className="ml-auto">Shift+P</kbd>
        </button>
      )}
    </section>
  );
}

const area = (v: number[], top: number) =>
  `M0 60${v.map((n, i) => `L${i} ${(60 - 58 * Math.min(1, Math.sqrt(n / top))).toFixed(1)}`).join("")}L255 60Z`;

function HistogramView({ id }: { id: number }) {
  const [h, setH] = useState<Histogram | null>(null);
  const [error, setError] = useState("");
  useEffect(() => {
    let live = true;
    // Skip frames that only flash by while an arrow key is held.
    const t = setTimeout(
      () =>
        ipc.histogram(id).then(
          (v) => {
            if (live) {
              setH(v);
              setError("");
            }
          },
          (e) => {
            if (!live) return;
            setH(null);
            setError(message(e));
          },
        ),
      90,
    );
    return () => {
      live = false;
      clearTimeout(t);
    };
  }, [id]);
  const top = h ? Math.max(1, ...[h.r, h.g, h.b].flatMap((c) => c.slice(2, 253))) : 1;
  const pc = (v: number) => (v > 0 && v < 0.001 ? "<0.1%" : `${(v * 100).toFixed(1)}%`);
  return (
    <section>
      <svg
        viewBox="0 0 255 60"
        preserveAspectRatio="none"
        className="block h-16 w-full bg-[#0f0f0f]"
        role="img"
        aria-label="Histogram of the camera's preview"
      >
        {h && (
          <g style={{ mixBlendMode: "screen" }}>
            <path d={area(h.r, top)} fill="#d23c32" style={{ mixBlendMode: "screen" }} />
            <path d={area(h.g, top)} fill="#2f9e44" style={{ mixBlendMode: "screen" }} />
            <path d={area(h.b, top)} fill="#3567d6" style={{ mixBlendMode: "screen" }} />
          </g>
        )}
      </svg>
      <p className="dim narrow mt-1.5 flex justify-between">
        {error ? (
          <span>No histogram for this frame</span>
        ) : (
          <>
            <span>Shadows {h ? pc(h.shadows) : ""}</span>
            <span>Highlights {h ? pc(h.highlights) : ""}</span>
          </>
        )}
      </p>
    </section>
  );
}

/** Close-ups of everybody in the frame, so eyes and focus can be judged without zooming. */
function FaceList({ id }: { id: number }) {
  const { faces, generation } = useStore();
  const burst = useStore((s) => s.groupOf.has(id));
  const list = faces.get(id);
  // The last frame's faces stay until the new ones are there, so the panel does not jump.
  const [shown, setShown] = useState<{ id: number; list: Face[]; gen: number } | null>(null);
  const [failed, setFailed] = useState(false);
  useEffect(() => {
    setFailed(false);
    if (list) {
      setShown({ id, list, gen: generation });
      return;
    }
    const t = setTimeout(() => loadFaces(id).catch(() => setFailed(true)), 220);
    return () => clearTimeout(t);
  }, [id, list, generation]);
  const now = shown?.gen === generation ? shown : null;
  const old = now?.id !== id;
  return (
    <section aria-label="Faces">
      <h2>
        Faces
        {burst && (
          <button type="button" className="btn dim -my-1 -mr-2 !px-2" onClick={() => show("faces")}>
            Whole burst <kbd>V</kbd>
          </button>
        )}
      </h2>
      {now?.list.length ? (
        <div className="facelist" data-old={old} data-testid="facelist">
          {now.list.slice(0, 12).map((f, i) => (
            <button
              // biome-ignore lint/suspicious/noArrayIndexKey: a place in the list, largest first
              key={i}
              type="button"
              disabled={old}
              aria-label={`Show face ${i + 1} at 100%`}
              onClick={() => lookAt(id, f)}
            >
              <img src={pixelUrl.face(generation, now.id, i)} alt="" draggable={false} />
            </button>
          ))}
        </div>
      ) : (
        <p className="dim">
          {failed ? "Could not look for faces." : old ? "Looking for faces" : "None found"}
        </p>
      )}
      {!old && now && now.list.length > 12 && <p className="dim mt-1.5">and {now.list.length - 12} more</p>}
    </section>
  );
}

function Facts({ f }: { f: Frame }) {
  const { groups, groupOf, frames, best } = useStore();
  const s = f.shot;
  const g = groupOf.get(f.id);
  const burst = g === undefined ? [] : groups[g];
  const sharp = burst.map((i) => frames[i]?.sharp ?? 0);
  const [low, high] = [Math.min(...sharp), Math.max(...sharp)];
  // Tiny differences stay tiny; from a quarter apart the bars use their full height.
  const weight = Math.min(1, (high / Math.max(1e-6, low) - 1) / 0.25);
  const small = f.previewEdge > 0 && Math.max(s.width, s.height) > f.previewEdge * 1.4;
  const rows: [string, React.ReactNode][] = [
    [
      "Exposure",
      [
        s.shutter && shutter(s.shutter),
        s.aperture && `f/${Number(s.aperture.toFixed(1))}`,
        s.iso && `ISO ${s.iso}`,
      ]
        .filter(Boolean)
        .join("  ") || "Not recorded",
    ],
    ["Lens", s.lens ?? "Not recorded"],
    [
      "Focal length",
      s.focal ? `${s.focal < 10 ? s.focal.toFixed(1) : Math.round(s.focal)} mm` : "Not recorded",
    ],
    ["Camera", s.model ?? "Not recorded"],
    ["Taken", s.taken !== null ? `${day(s.taken)}, ${clock(s.taken)}` : "Not recorded"],
    ...(f.clock
      ? ([["Clock", `${f.clock > 0 ? "+" : "−"}${span(Math.abs(f.clock))}`]] as [string, string][])
      : []),
    ["Size", s.width ? `${s.width} × ${s.height}, ${bytes(f.size)}` : bytes(f.size)],
  ];
  if (f.companion) rows.push(["Paired with", f.companion]);
  if (small)
    rows.push([
      "Preview",
      f.previewEdge * 2 >= Math.max(s.width, s.height)
        ? `${f.previewEdge} px is all this camera stored`
        : `${f.previewEdge} px. 100% is developed from the RAW`,
    ]);
  if (!s.width && !s.model)
    return (
      <section>
        <p className="dim">No shooting data. {bytes(f.size)}.</p>
      </section>
    );
  return (
    <section>
      <dl className="facts m-0">
        {rows.map(([k, v]) => (
          <div key={k} className="contents">
            <dt>{k}</dt>
            <dd className="narrow">{v}</dd>
          </div>
        ))}
      </dl>
      {burst.length > 1 && (
        <div className="mt-3">
          <p className="dim mb-1.5 flex justify-between">
            <span>
              Frame {burst.indexOf(f.id) + 1} of {burst.length} in this burst
            </span>
            <span>{best.has(f.id) ? "Sharpest" : ""}</span>
          </p>
          <div
            className="flex h-7 items-end gap-0.5"
            role="img"
            aria-label="Relative sharpness of each frame in the burst. A hint only."
          >
            {burst.slice(0, 40).map((id, i) => (
              <i
                key={id}
                className="min-w-0.5 flex-1"
                title={frames[id]?.name}
                style={{
                  height: `${100 - 78 * weight * ((high - sharp[i]) / Math.max(1e-6, high - low))}%`,
                  background: id === f.id ? "var(--text)" : "var(--edge-strong)",
                }}
              />
            ))}
          </div>
          <p className="dim narrow mt-1.5">Sharpness compared within the burst. Only a hint.</p>
        </div>
      )}
    </section>
  );
}

const MAIN = ["caption", "keywords", "headline", "creator", "copyright", "city"];

function Caption({ f }: { f: Frame }) {
  const version = useStore((s) => s.fieldsVersion);
  const count = useStore((s) => (s.view === "compare" ? 1 : Math.max(1, s.selected.size)));
  const [fields, setFields] = useState<Fields | null>(null);
  const [draft, setDraft] = useState<Record<string, string>>({});
  const [more, setMore] = useState(false);
  const [error, setError] = useState("");
  const [preview, setPreview] = useState("");
  const [templates, setTemplates] = useState<Template[]>([]);
  const live = useRef(true);
  useEffect(() => {
    live.current = true;
    return () => {
      live.current = false;
    };
  }, []);
  // biome-ignore lint/correctness/useExhaustiveDependencies: version reloads after undo and batch edits
  useEffect(() => {
    const t = setTimeout(() => {
      ipc.getFields(f.id).then(
        (v) => {
          if (!live.current) return;
          setFields(v);
          setDraft({});
          setError("");
        },
        (e) => live.current && setError(message(e)),
      );
    }, 120);
    return () => clearTimeout(t);
  }, [f.id, version]);
  const panel = useStore((s) => s.panel);
  useEffect(() => {
    // Settings may have changed the list, so read it again when the dialog closes.
    if (panel === null) loadTemplates().then(setTemplates, fail);
  }, [panel]);

  const save = async (key: string) => {
    const text = draft[key];
    if (text === undefined || (count > 1 ? !text.trim() : text === toText(fields?.[key]))) return;
    const ids = targets();
    const ok = await saveFields(
      ids.map((id) => ({ id, fields: { [key]: fromText(key, text) } })),
      { expand: true, appendKeywords: count > 1, onlyEmpty: false },
    );
    if (ok && count > 1) {
      notify(`${plural(ids.length, "frame")} updated.`, "info", { label: "Undo", run: undo });
      setDraft((d) => ({ ...d, [key]: "" }));
    }
  };
  const type = (key: string, value: string) => {
    setDraft((d) => ({ ...d, [key]: value }));
    if (/[\\{]/.test(value))
      ipc.previewText(f.id, value).then(
        (v) => live.current && setPreview(v === value ? "" : v),
        (e) => live.current && setPreview(message(e)),
      );
    else setPreview("");
  };
  const apply = async (t: Template) => {
    const clean = Object.fromEntries(Object.entries(t.fields).filter(([, v]) => !isBlank(v)));
    const ids = targets();
    if (
      await saveFields(
        ids.map((id) => ({ id, fields: clean })),
        { expand: true, appendKeywords: true, onlyEmpty: false },
      )
    )
      notify(`"${t.name}" applied to ${plural(ids.length, "frame")}.`);
  };
  const names = FIELD_NAMES.filter((n) => more || MAIN.includes(n.key) || !isBlank(fields?.[n.key]));
  return (
    <section>
      <h2>
        <span>{count > 1 ? `Caption for ${count} frames` : "Caption"}</span>
        <Menu
          trigger={
            <button type="button" className="btn -mr-2 !h-6 !px-2 font-normal">
              Template <Icon name="down" size={12} />
            </button>
          }
        >
          {templates.map((t) => (
            <MenuItem key={t.id} onClick={() => apply(t)}>
              <span className="clip">{t.name}</span>
            </MenuItem>
          ))}
          {templates.length > 0 && <MenuRule />}
          <MenuItem onClick={() => openSettings("Templates")}>Edit templates</MenuItem>
        </Menu>
      </h2>
      {error ? (
        <p className="problem">
          <Icon name="warn" />
          <span>{error}</span>
        </p>
      ) : (
        <div className="cap-form">
          {names.map((n) => {
            const p = {
              id: `cap-${n.key}`,
              className: "field",
              disabled: !fields,
              value: draft[n.key] ?? (count > 1 ? "" : toText(fields?.[n.key])),
              placeholder:
                count > 1 ? (n.key === "keywords" ? "Added to what is there" : "Unchanged") : undefined,
              onChange: (e: React.ChangeEvent<HTMLInputElement | HTMLTextAreaElement>) =>
                type(n.key, e.target.value),
              onBlur: () => {
                setPreview("");
                save(n.key);
              },
              onKeyDown: (e: React.KeyboardEvent<HTMLElement>) => {
                if (e.key === "Escape") {
                  setDraft((d) => ({ ...d, [n.key]: count > 1 ? "" : toText(fields?.[n.key]) }));
                  requestAnimationFrame(() => (document.activeElement as HTMLElement | null)?.blur());
                } else if (e.key === "Enter" && (e.ctrlKey || !n.rows)) e.currentTarget.blur();
              },
            };
            return (
              <div key={n.key}>
                <label htmlFor={p.id}>{n.label}</label>
                {n.rows ? <textarea rows={n.rows} {...p} /> : <input {...p} />}
                {preview && document.activeElement?.id === p.id && (
                  <p className="!text-(--amber-text)" role="status">
                    {preview}
                  </p>
                )}
              </div>
            );
          })}
          <button type="button" className="btn -ml-2 justify-self-start" onClick={() => setMore(!more)}>
            {more ? "Fewer fields" : "All fields"}
          </button>
        </div>
      )}
    </section>
  );
}
