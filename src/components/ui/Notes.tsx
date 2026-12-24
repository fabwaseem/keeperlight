// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

import { useEffect, useState } from "react";
import { dismiss, type Note, useStore } from "../../lib/store";
import { Icon } from "./Icon";

/** Dialogs show messages in their own title row; the palette has none. */
export const useDialogOpen = () => useStore((s) => s.panel !== null && s.panel !== "palette");

/**
 * The newest message. It sits in the tray below the photos, in the title row of an open dialog, or, on
 * screens without photos, near the bottom. It never lies on a photo or on the film.
 */
export function Notes({ place }: { place: "tray" | "dialog" | "float" }) {
  const note = useStore((s) => s.notes.at(-1));
  return (
    <div className={`notes in-${place}`} role="status">
      {note && <One key={note.id} note={note} />}
    </div>
  );
}

function One({ note }: { note: Note }) {
  const [over, setOver] = useState(false);
  const [focus, setFocus] = useState(false);
  const held = over || focus;
  useEffect(() => {
    if (held) return;
    const from = performance.now();
    const t = setTimeout(() => dismiss(note.id), note.left);
    return () => {
      clearTimeout(t);
      note.left = Math.max(1500, note.left - (performance.now() - from));
    };
  }, [held, note]);
  // A click must not move the focus here: the culling keys go on working.
  const keep = (e: React.MouseEvent) => e.preventDefault();
  return (
    // biome-ignore lint/a11y/noStaticElementInteractions: hovering or focusing only holds the clock
    <div
      className="note"
      data-tone={note.tone}
      onPointerEnter={() => setOver(true)}
      onPointerLeave={() => setOver(false)}
      onFocus={() => setFocus(true)}
      onBlur={() => setFocus(false)}
    >
      {note.tone === "error" && (
        <span className="problem">
          <Icon name="warn" />
        </span>
      )}
      <span className="text" title={note.text}>
        {note.text}
      </span>
      {note.action && (
        <button
          type="button"
          className="btn line"
          onMouseDown={keep}
          onClick={() => {
            dismiss(note.id);
            note.action?.run();
          }}
        >
          {note.action.label}
        </button>
      )}
      <button
        type="button"
        className="btn icon"
        aria-label="Dismiss"
        onMouseDown={keep}
        onClick={() => dismiss(note.id)}
      >
        <Icon name="close" size={14} />
      </button>
    </div>
  );
}
