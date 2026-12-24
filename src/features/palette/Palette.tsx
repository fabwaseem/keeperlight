// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

import { Dialog as D } from "@base-ui/react/dialog";
import { useEffect, useMemo, useRef, useState } from "react";
import { Dialog } from "../../components/ui/controls";
import { COMMANDS, showKey } from "../../lib/commands";
import { baseName } from "../../lib/format";
import { go, openFolder, openPanel, useStore } from "../../lib/store";

export function Palette() {
  const open = useStore((s) => s.panel === "palette");
  return (
    <D.Root open={open} onOpenChange={(o) => !o && openPanel(null)} modal="trap-focus">
      <D.Portal>
        <D.Backdrop className="shade z-40" />
        <D.Popup
          className="dialog z-40 !mt-[12vh]"
          style={{ "--w": "560px" } as React.CSSProperties}
          aria-label="Command palette"
        >
          {open && <List />}
        </D.Popup>
      </D.Portal>
    </D.Root>
  );
}

function List() {
  const { frames, info } = useStore();
  const [q, setQ] = useState("");
  const [at, setAt] = useState(0);
  const list = useRef<HTMLDivElement>(null);
  const items = useMemo(() => {
    const words = q.toLowerCase().split(/\s+/).filter(Boolean);
    const hit = (t: string) => words.every((w) => t.toLowerCase().includes(w));
    const c = COMMANDS.filter(
      (c) => c.id !== "palette" && (!c.when || c.when()) && hit(`${c.label} ${c.group}`),
    ).map((c) => ({ id: c.id, label: c.label, end: c.keys[0] ? showKey(c.keys[0]) : "", run: c.run }));
    const r = (info?.recents ?? [])
      .filter((r) => r.available && words.length && hit(`open ${baseName(r.path)}`))
      .map((r) => ({
        id: r.path,
        label: `Open ${baseName(r.path)}`,
        end: "Recent",
        run: () => void openFolder(r.path),
      }));
    const f = words.length
      ? frames
          .filter((f) => hit(f.name))
          .slice(0, 8)
          .map((f) => ({ id: `f${f.id}`, label: f.name, end: "Frame", run: () => go(f.id) }))
      : [];
    return [...c, ...r, ...f];
  }, [q, frames, info]);
  useEffect(() => {
    list.current?.children[at]?.scrollIntoView({ block: "nearest" });
  }, [at]);
  const run = (i: number) => {
    const x = items[i];
    if (!x) return;
    openPanel(null);
    x.run();
  };
  return (
    <>
      <input
        className="h-11 border-0 border-b border-(--line) bg-transparent px-4 text-[15px] !outline-none"
        placeholder="Type a command, folder or file name"
        aria-label="Search commands"
        role="combobox"
        aria-expanded="true"
        aria-controls="palette-list"
        aria-activedescendant={items[at] ? `p-${at}` : undefined}
        value={q}
        onChange={(e) => {
          setQ(e.target.value);
          setAt(0);
        }}
        onKeyDown={(e) => {
          if (e.key === "ArrowDown" || e.key === "ArrowUp") {
            e.preventDefault();
            const n = items.length;
            if (n) setAt((at + (e.key === "ArrowDown" ? 1 : -1) + n) % n);
          } else if (e.key === "Enter") {
            e.preventDefault();
            run(at);
          }
        }}
      />
      <div className="palette-list" id="palette-list" role="listbox" ref={list}>
        {items.map((x, i) => (
          // biome-ignore lint/a11y/useKeyWithClickEvents: the input handles keys for the whole list
          <div
            key={x.id}
            id={`p-${i}`}
            role="option"
            tabIndex={-1}
            aria-selected={i === at}
            className="item"
            data-highlighted={i === at ? "" : undefined}
            onMouseMove={() => i !== at && setAt(i)}
            onClick={() => run(i)}
          >
            <span className="clip">{x.label}</span>
            <kbd>{x.end}</kbd>
          </div>
        ))}
        {!items.length && <p className="dim p-3">Nothing matches "{q}".</p>}
      </div>
    </>
  );
}

export function Shortcuts() {
  const open = useStore((s) => s.panel === "shortcuts");
  const groups = ["Cull", "Move around", "View", "Folder", "App"] as const;
  return (
    <Dialog open={open} onClose={() => openPanel(null)} title="Keyboard shortcuts" width={760} reading>
      <div className="keys">
        {groups.map((g) => (
          <section key={g}>
            <h3>{g}</h3>
            {COMMANDS.filter((c) => c.group === g && c.keys.length).map((c) => (
              <div key={c.id}>
                <span>{c.label}</span>
                <span className="flex gap-1">
                  {c.keys.map((k) => (
                    <kbd key={k} className="cap">
                      {showKey(k)}
                    </kbd>
                  ))}
                </span>
              </div>
            ))}
          </section>
        ))}
        <section>
          <h3>Mouse</h3>
          <div>
            <span>100% at a point, drag to pan</span>
            <span className="dim">Click</span>
          </div>
          <div>
            <span>Zoom, or resize sheet frames with Ctrl</span>
            <span className="dim">Wheel</span>
          </div>
        </section>
      </div>
    </Dialog>
  );
}
