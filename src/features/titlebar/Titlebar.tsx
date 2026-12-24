// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { useEffect, useMemo, useRef, useState } from "react";
import { IconButton, Menu, MenuItem, MenuRule, Tip } from "../../components/ui/controls";
import { Icon } from "../../components/ui/Icon";
import { chooseFolder, openSample, runCommand } from "../../lib/commands";
import { baseName, num } from "../../lib/format";
import { ipc } from "../../lib/ipc";
import { closeFolder, counts, fail, openFolder, openPanel, show, useStore, type View } from "../../lib/store";

const VIEWS: { id: View; label: string; tip: string; key: string }[] = [
  { id: "grid", label: "Sheet", tip: "Contact sheet", key: "G" },
  { id: "loupe", label: "Single", tip: "One frame", key: "E" },
  { id: "compare", label: "Compare", tip: "2 to 4 frames side by side", key: "C" },
  { id: "faces", label: "Faces", tip: "Every face in the burst, side by side", key: "V" },
  { id: "day", label: "Shortlist", tip: "A balanced selection of the whole day", key: "D" },
];

export function Titlebar() {
  const { folder, phase, view, frames, order, info } = useStore();
  const { picks, rejects, open } = useMemo(() => counts(frames), [frames]);
  const ready = phase === "ready";
  const recents = info?.recents.filter((r) => r.available && r.path !== folder).slice(0, 8) ?? [];
  const of =
    order.length === frames.length ? num(frames.length) : `${num(order.length)} of ${num(frames.length)}`;
  const words = `${of} ${frames.length === 1 ? "frame" : "frames"}, ${num(picks)} picked, ${num(rejects)} rejected, ${num(open)} to go`;
  return (
    <div className="titlebar" data-tauri-drag-region>
      <div className="left" data-tauri-drag-region>
        <Mark />
        <Menu
          trigger={
            <button type="button" className="btn fade min-w-0" title={folder ?? undefined}>
              <span className="clip max-w-56 min-w-8">{folder ? baseName(folder) : "Open"}</span>
              <Icon name="down" size={14} />
            </button>
          }
        >
          <MenuItem onClick={chooseFolder} keys="Ctrl+O">
            Open folder or card
          </MenuItem>
          <MenuItem onClick={() => openPanel("ingest")} keys="Ctrl+I">
            Copy from card
          </MenuItem>
          {recents.length > 0 && <MenuRule />}
          {recents.map((r) => (
            <MenuItem key={r.path} onClick={() => openFolder(r.path)}>
              <span className="clip" title={r.path}>
                {baseName(r.path)}
              </span>
              <span className="end dim narrow">{num(r.frames)}</span>
            </MenuItem>
          ))}
          <MenuRule />
          <MenuItem onClick={() => openPanel("clocks")} disabled={!ready || !frames.length}>
            Match camera clocks
          </MenuItem>
          <MenuItem onClick={openSample}>Open the sample shoot</MenuItem>
          <MenuItem onClick={() => runCommand("reload")} keys="F5" disabled={!ready}>
            Read the folder again
          </MenuItem>
          <MenuItem onClick={closeFolder} keys="Ctrl+W" disabled={!ready}>
            Close folder
          </MenuItem>
        </Menu>
        {ready && frames.length > 0 && (
          <span data-tauri-drag-region className="tally narrow dim fade" title={words}>
            <span className="sr-only" data-testid="tally">
              {words}
            </span>
            <span aria-hidden="true">
              {of}
              <Icon name="ring" size={12} />
              {num(picks)}
              <Icon name="cross" size={12} />
              {num(rejects)}
              <span className="only-wide">{open ? `${num(open)} to go` : "all marked"}</span>
            </span>
          </span>
        )}
      </div>
      <div className="fade">
        {ready && frames.length > 0 && (
          <div className="seg">
            {VIEWS.map((v) => (
              <Tip key={v.id} text={v.tip} keys={v.key}>
                <button type="button" className="btn" aria-pressed={view === v.id} onClick={() => show(v.id)}>
                  {v.label}
                </button>
              </Tip>
            ))}
          </div>
        )}
      </div>
      <div className="right" data-tauri-drag-region>
        <div className="fade flex items-center gap-0.5 pr-1">
          {ready && (
            <button
              type="button"
              className="btn"
              disabled={!order.length}
              onClick={() => openPanel("export")}
            >
              <Icon name="out" /> Export
            </button>
          )}
          <IconButton
            icon="search"
            label="Command palette"
            keys="Ctrl+K"
            onClick={() => openPanel("palette")}
          />
          <IconButton icon="settings" label="Settings" keys="Ctrl+," onClick={() => openPanel("settings")} />
        </div>
        <WindowButtons />
      </div>
    </div>
  );
}

export const Mark = () => (
  <svg className="mark" viewBox="0 0 18 18" fill="none" aria-hidden="true">
    <rect x="1" y="2" width="16" height="14" rx="1.5" fill="#0b0b0b" stroke="#6e6e6e" strokeWidth=".6" />
    <rect x="3.5" y="5" width="11" height="8" fill="#5a5a5a" />
    <path
      d="M13.600 5.200C11 2.800 4.600 3.400 3.700 7.800c-.9 4.600 4 6.400 7.700 5.300 3.500-1 4.800-4.400 3-6.800"
      stroke="#ff9b2f"
      strokeWidth="1.500"
      strokeLinecap="round"
    />
  </svg>
);

function WindowButtons() {
  const win = getCurrentWindow();
  const max = useRef<HTMLButtonElement>(null);
  const [zoomed, setZoomed] = useState(false);
  const [hover, setHover] = useState(false);
  useEffect(() => {
    // Rust keeps a real maximise button over this one, which is what snap layouts need.
    const place = () => {
      const r = max.current?.getBoundingClientRect();
      if (r) ipc.setMaxButton({ x: r.x, y: r.y, w: r.width, h: r.height }).catch(() => {});
      win
        .isMaximized()
        .then(setZoomed)
        .catch(() => {});
    };
    place();
    window.addEventListener("resize", place);
    const off = listen<boolean>("max-hover", (e) => setHover(e.payload));
    return () => {
      window.removeEventListener("resize", place);
      off.then((f) => f());
    };
  }, [win]);
  return (
    <div className="flex">
      <button
        type="button"
        className="win"
        tabIndex={-1}
        aria-label="Minimise"
        onClick={() => win.minimize().catch(fail)}
      >
        <Icon name="min" />
      </button>
      <button
        ref={max}
        type="button"
        className="win"
        tabIndex={-1}
        data-hover={hover}
        aria-label={zoomed ? "Restore" : "Maximise"}
        onClick={() => win.toggleMaximize().catch(fail)}
      >
        <Icon name={zoomed ? "restore" : "max"} />
      </button>
      <button
        type="button"
        className="win close"
        tabIndex={-1}
        aria-label="Close"
        onClick={() => win.close().catch(fail)}
      >
        <Icon name="close" />
      </button>
    </div>
  );
}
