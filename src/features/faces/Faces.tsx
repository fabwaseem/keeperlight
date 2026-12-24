// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

import { useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import { Icon } from "../../components/ui/Icon";
import { Name, pickName, Rated } from "../../components/ui/Marks";
import { Notes, useDialogOpen } from "../../components/ui/Notes";
import { matchFaces, softer } from "../../lib/faces";
import { plural } from "../../lib/format";
import { type Face, message, pixelUrl, SHUT } from "../../lib/ipc";
import { faceFrames, loadFaces, lookAt, show, useStore } from "../../lib/store";

/** Every face in a burst side by side: one column per frame, one row per person. */
export function Faces() {
  const s = useStore();
  const { frames, faces, current, generation, selected, order, groups, groupOf } = s;
  const cols = useMemo(
    () => faceFrames({ selected, order, current, groups, groupOf }),
    [selected, order, current, groups, groupOf],
  );
  const key = cols.join();
  const [failed, setFailed] = useState("");
  const box = useRef<HTMLDivElement>(null);
  const [width, setWidth] = useState(0);
  useLayoutEffect(() => {
    if (!box.current) return;
    const o = new ResizeObserver(([e]) => setWidth(e.contentRect.width));
    o.observe(box.current);
    return () => o.disconnect();
  }, []);
  // Two at a time, and none any more once the user has moved on.
  // biome-ignore lint/correctness/useExhaustiveDependencies: the key stands for the frames
  useEffect(() => {
    let live = true;
    setFailed("");
    const at = Math.max(0, cols.indexOf(useStore.getState().current ?? -1));
    const todo = cols.toSorted((a, b) => Math.abs(cols.indexOf(a) - at) - Math.abs(cols.indexOf(b) - at));
    const work = async () => {
      for (let id = todo.shift(); id !== undefined && live; id = todo.shift())
        await loadFaces(id).catch((e) => live && setFailed(message(e)));
    };
    const t = setTimeout(() => {
      work();
      work();
    }, 60);
    return () => {
      live = false;
      clearTimeout(t);
    };
  }, [key, generation]);

  const found = useMemo(() => cols.map((id) => faces.get(id) ?? []), [cols, faces]);
  const rows = useMemo(() => matchFaces(found), [found]);
  const waiting = cols.filter((id) => !faces.has(id)).length;
  const done = cols.length - waiting;
  const cell = Math.round(Math.min(240, Math.max(104, (width - 24) / Math.max(1, cols.length) - 6)));
  // biome-ignore lint/correctness/useExhaustiveDependencies: a changed layout moves the column too
  useEffect(() => {
    box.current
      ?.querySelector('[data-active="true"]')
      ?.scrollIntoView({ block: "nearest", inline: "nearest" });
  }, [current, key, cell]);
  const dialog = useDialogOpen();
  const pick = (id: number) => useStore.setState({ current: id });
  const f = current === null ? null : frames[current];

  return (
    <div className="stagebox stagecol" data-testid="faces" data-waiting={waiting}>
      <div className="faces" ref={box}>
        <div className="facegrid" style={{ gridTemplateColumns: `repeat(${cols.length}, ${cell}px)` }}>
          {cols.map((id) => (
            <button
              key={id}
              type="button"
              tabIndex={-1}
              className="facehead"
              data-active={id === current}
              data-frame={id}
              aria-label={`${frames[id].name}, ${pickName(frames[id].pick)}`}
              aria-current={id === current}
              onClick={() => pick(id)}
              onContextMenu={() => pick(id)}
              onDoubleClick={() => {
                pick(id);
                show("loupe");
              }}
            >
              <img src={pixelUrl.thumb(generation, id)} alt="" draggable={false} />
              <span className="narrow">
                <Mark pick={frames[id].pick} />
                <Name tail={5}>{frames[id].name.replace(/\.[^.]+$/, "")}</Name>
                <Rated n={frames[id].rating} />
              </span>
            </button>
          ))}
          {rows.map((r, i) =>
            r.cells.map((n, c) => {
              const id = cols[c];
              const face: Face | undefined = n === null ? undefined : found[c][n];
              const shut = !!face && face.eyes !== null && face.eyes < SHUT;
              // Closed lids have less detail, so a blink must not be called soft as well.
              const soft = face && !shut && softer(r, found, c);
              return (
                <button
                  // biome-ignore lint/suspicious/noArrayIndexKey: a row is a place in the picture, not a person
                  key={`${i}-${id}`}
                  type="button"
                  tabIndex={-1}
                  className="face"
                  data-active={id === current}
                  data-rejected={frames[id].pick === -1}
                  disabled={!face}
                  aria-label={`Face ${i + 1} in ${frames[id].name}${shut ? ", eyes closed?" : ""}${soft ? ", softer" : ""}`}
                  onClick={() => pick(id)}
                  onContextMenu={() => pick(id)}
                  onDoubleClick={() => face && lookAt(id, face)}
                >
                  {face ? (
                    <img
                      src={pixelUrl.face(generation, id, n ?? 0)}
                      alt=""
                      draggable={false}
                      style={{ height: cell }}
                    />
                  ) : (
                    <span className="dim" style={{ height: cell }}>
                      {faces.has(id) ? "Not found" : ""}
                    </span>
                  )}
                  <small className="narrow" data-shut={shut}>
                    {shut ? "Eyes closed?" : soft ? "Softer" : ""}
                  </small>
                </button>
              );
            }),
          )}
        </div>
        {!rows.length && (
          <div className="facemsg">
            {failed ? (
              <p className="problem" role="alert">
                <Icon name="warn" />
                {failed}
              </p>
            ) : waiting ? (
              <p className="dim">Looking for faces</p>
            ) : (
              <>
                <h2>No faces found here</h2>
                <p className="dim">
                  Faces turned away, in deep shadow or very small in the picture are not found.
                </p>
                <button type="button" className="btn line" onClick={() => show("loupe")}>
                  Show the whole frame
                </button>
              </>
            )}
          </div>
        )}
      </div>
      <div className="tray">
        {f && (
          <>
            <Mark pick={f.pick} />
            <span className="narrow flex min-w-0">
              <Name>{f.name}</Name>
            </span>
            <Rated n={f.rating} />
          </>
        )}
        {(!s.notes.length || dialog) && (
          <span className="dim fade clip" role="status">
            {waiting
              ? `Looking for faces, ${done} of ${cols.length} frames`
              : rows.length
                ? `${plural(rows.length, "face")} in ${plural(cols.length, "frame")}. Double-click one to see it at 100%.`
                : ""}
          </span>
        )}
        {dialog ? <span className="flex-1" /> : <Notes place="tray" />}
      </div>
    </div>
  );
}

const Mark = ({ pick }: { pick: number }) =>
  pick === 0 ? null : (
    <span
      className="flex-none"
      style={{ color: pick === 1 ? "var(--mark-pick)" : "var(--mark-reject)" }}
      role="img"
      aria-label={pick === 1 ? "Picked" : "Rejected"}
    >
      <Icon name={pick === 1 ? "ring" : "cross"} size={14} />
    </span>
  );
