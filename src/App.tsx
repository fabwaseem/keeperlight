// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

import { ContextMenu } from "@base-ui/react/context-menu";
import { Tooltip } from "@base-ui/react/tooltip";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { useEffect, useState } from "react";
import { Notes, useDialogOpen } from "./components/ui/Notes";
import { Clocks } from "./features/clocks/Clocks";
import { Day, DayBar } from "./features/day/Day";
import { Export } from "./features/export/Export";
import { Faces } from "./features/faces/Faces";
import { Filmstrip } from "./features/filmstrip/Filmstrip";
import { FilterBar } from "./features/filter/FilterBar";
import { Grid } from "./features/grid/Grid";
import { InfoPanel } from "./features/info/InfoPanel";
import { Ingest } from "./features/ingest/Ingest";
import { Palette, Shortcuts } from "./features/palette/Palette";
import { Settings } from "./features/settings/Settings";
import { Stage } from "./features/stage/Stage";
import { Start } from "./features/start/Start";
import { Titlebar } from "./features/titlebar/Titlebar";
import { COMMANDS, chooseFolder, commandFor, runCommand, showKey } from "./lib/commands";
import { NO_FILTER } from "./lib/order";
import {
  fail,
  openFolder,
  refreshInfo,
  setFaded,
  setFilter,
  show,
  sidecarResult,
  useStore,
  viewOf,
} from "./lib/store";

function useTheme() {
  const choice = useStore((s) => s.settings.theme);
  const [theme, setTheme] = useState("dark");
  useEffect(() => {
    const q = matchMedia("(prefers-color-scheme: light)");
    const apply = () => {
      const t = choice === "system" ? (q.matches ? "light" : "dark") : choice;
      document.documentElement.dataset.theme = t;
      setTheme(t);
    };
    apply();
    getCurrentWindow()
      .setTheme(choice === "system" ? null : choice)
      .catch(() => {});
    q.addEventListener("change", apply);
    return () => q.removeEventListener("change", apply);
  }, [choice]);
  return theme;
}

const typing = (t: EventTarget | null) =>
  t instanceof HTMLElement && !!t.closest("input, textarea, [contenteditable]");

function useKeys() {
  useEffect(() => {
    let streak = 0;
    let rest = { x: -1, y: -1 };
    const down = (e: KeyboardEvent) => {
      const s = useStore.getState();
      if (e.key === "Escape" && !s.panel && !document.querySelector(".pop[data-open]")) {
        if (typing(e.target)) return;
        if (s.faded) setFaded(false);
        else if (s.zoom.scale !== null && (s.view === "loupe" || s.view === "compare"))
          useStore.setState({ zoom: { ...s.zoom, scale: null }, zooms: {} });
        else if (s.view === "compare" || s.view === "faces" || s.view === "day") show("loupe");
        else if (s.selected.size) useStore.setState({ selected: new Set() });
        else if (s.view === "loupe" && s.order.length) useStore.setState({ view: "grid" });
        return;
      }
      const c = commandFor(e);
      if (!c) return;
      if (document.querySelector(".pop[data-open]")) return;
      if (
        typing(e.target) &&
        !(e.ctrlKey && ["palette", "settings", "open", "export", "ingest"].includes(c.id)) &&
        c.id !== "fullscreen"
      )
        return;
      if (s.panel) return;
      // A focused control keeps the keys it needs itself.
      const el =
        e.target instanceof HTMLElement
          ? e.target.closest("[role=slider], [role=tab], button:not([role=option])")
          : null;
      if (
        el &&
        (el.getAttribute("role") === "slider" || el.getAttribute("role") === "tab") &&
        /^Arrow|Home|End/.test(e.key)
      )
        return;
      if (el?.matches(":focus-visible") && (e.key === " " || e.key === "Enter")) return;
      e.preventDefault();
      if (c.when && !c.when()) return;
      if (e.repeat && !/Arrow/.test(e.key)) return;
      performance.mark("kl-key");
      c.run();
      if (!c.cull) return;
      streak++;
      if (
        streak >= 2 &&
        useStore.getState().settings.fade &&
        !["grid", "day"].includes(useStore.getState().view)
      ) {
        setFaded(true);
        rest = { x: -1, y: -1 };
      }
    };
    const move = (e: PointerEvent) => {
      if (rest.x < 0) rest = { x: e.clientX, y: e.clientY };
      if (Math.hypot(e.clientX - rest.x, e.clientY - rest.y) < 8) return;
      streak = 0;
      setFaded(false);
      rest = { x: e.clientX, y: e.clientY };
    };
    window.addEventListener("keydown", down);
    window.addEventListener("pointermove", move);
    return () => {
      window.removeEventListener("keydown", down);
      window.removeEventListener("pointermove", move);
    };
  }, []);
}

export function App() {
  const s = useStore();
  const v = viewOf(s);
  const theme = useTheme();
  useKeys();
  const [dropping, setDropping] = useState(false);
  useEffect(() => {
    refreshInfo().then((i) => {
      if (i.launch) openFolder(i.launch);
    }, fail);
    const off = [
      listen<{ id: number | null; error: string | null }>("sidecar", (e) =>
        sidecarResult(e.payload.id, e.payload.error),
      ),
      listen<string>("open-folder", (e) => openFolder(e.payload)),
      getCurrentWebview().onDragDropEvent((e) => {
        if (e.payload.type === "drop") {
          setDropping(false);
          const p = e.payload.paths[0];
          if (p) openFolder(p);
        } else setDropping(e.payload.type !== "leave");
      }),
    ];
    return () => {
      for (const o of off) o.then((f) => f());
    };
  }, []);

  const ready = s.phase === "ready";
  const any = ready && s.order.length > 0;
  const dialog = useDialogOpen();
  const busy = ready && (s.read.done < s.read.total || s.analysed.done < s.analysed.total);
  return (
    <Tooltip.Provider>
      <div className={`app ${s.faded && any ? "faded" : ""}`}>
        <Titlebar />
        {ready && s.frames.length > 0 && (v.filters || (s.view === "day" && any)) ? (
          <div className="fade">{s.view === "day" && any ? <DayBar /> : <FilterBar />}</div>
        ) : (
          <div />
        )}
        <div className="middle">
          {any ? (
            <FrameMenu>
              {s.view === "grid" ? (
                <Grid />
              ) : s.view === "faces" ? (
                <Faces />
              ) : s.view === "day" ? (
                <Day />
              ) : (
                <Stage theme={theme} />
              )}
            </FrameMenu>
          ) : (
            <div className="stagebox">
              {s.phase === "start" && <Start />}
              {s.phase === "opening" && <div className="stagemsg dim">Opening folder</div>}
              {ready && !s.frames.length && (
                <div className="stagemsg">
                  <h2>No photos in this folder</h2>
                  <p className="dim">
                    Keeperlight looks for RAW and JPEG files
                    {s.settings.subfolders
                      ? " here and in subfolders"
                      : ". Subfolders are switched off in Settings"}
                    .
                  </p>
                  <p className="dim narrow">{s.folder}</p>
                  <div className="flex gap-2">
                    <button type="button" className="btn go" onClick={chooseFolder}>
                      Open another folder
                    </button>
                    <button type="button" className="btn line" onClick={() => runCommand("reload")}>
                      Look again
                    </button>
                  </div>
                </div>
              )}
              {ready && s.frames.length > 0 && (
                <div className="stagemsg">
                  <h2>{s.filter.missed ? "No moment was missed" : "No frames match this filter"}</h2>
                  <p className="dim">
                    {s.filter.missed
                      ? "Every moment of this shoot has at least one pick or star, or was rejected as a whole."
                      : `All ${s.frames.length} frames are still in the folder.`}
                  </p>
                  <button type="button" className="btn go" onClick={() => setFilter(NO_FILTER)}>
                    {s.filter.missed ? "Show all frames" : "Clear filter"}
                  </button>
                </div>
              )}
            </div>
          )}
          {any && v.info && <InfoPanel />}
        </div>
        <div className="relative">
          {any && s.view !== "grid" && (
            <FrameMenu strip>
              <Filmstrip />
            </FrameMenu>
          )}
          {busy && (
            <div
              className="fade absolute top-0 right-0 left-0 z-10 h-0.5"
              role="progressbar"
              aria-label="Reading the folder"
              aria-valuemin={0}
              aria-valuemax={100}
              aria-valuenow={Math.round(
                (s.read.done < s.read.total
                  ? s.read.done / s.read.total
                  : s.analysed.done / s.analysed.total) * 100,
              )}
            >
              <i
                className="block h-full bg-(--amber)"
                style={{
                  width: `${(s.read.done < s.read.total ? s.read.done / s.read.total : s.analysed.done / s.analysed.total) * 100}%`,
                }}
              />
            </div>
          )}
        </div>
      </div>
      {dropping && (
        <div className="shade z-50 grid place-items-center">
          <h2 className="rounded-[6px] bg-(--raised) px-5 py-3">Drop a folder to open it</h2>
        </div>
      )}
      <Settings />
      <Ingest />
      <Export />
      <Clocks />
      <Palette />
      <Shortcuts />
      {!any && !dialog && <Notes place="float" />}
    </Tooltip.Provider>
  );
}

const MENU = [
  ["pick", "reject", "unflag", "keepbest"],
  ["loupe", "compare", "faces", "day", "openstack"],
  ["export", "reveal"],
];
function FrameMenu({ children, strip }: { children: React.ReactNode; strip?: boolean }) {
  return (
    <ContextMenu.Root>
      <ContextMenu.Trigger render={<div className={strip ? "" : "stagebox"} />}>
        {children}
      </ContextMenu.Trigger>
      <ContextMenu.Portal>
        <ContextMenu.Positioner className="z-50">
          <ContextMenu.Popup className="pop">
            {MENU.map((g, i) => (
              <div key={g[0]}>
                {i > 0 && <ContextMenu.Separator className="rule" />}
                {g.map((id) => {
                  const c = COMMANDS.find((x) => x.id === id);
                  if (!c || (c.when && !c.when())) return null;
                  return (
                    <ContextMenu.Item key={id} className="item" onClick={c.run}>
                      {c.label}
                      {c.keys[0] && <kbd>{showKey(c.keys[0])}</kbd>}
                    </ContextMenu.Item>
                  );
                })}
              </div>
            ))}
          </ContextMenu.Popup>
        </ContextMenu.Positioner>
      </ContextMenu.Portal>
    </ContextMenu.Root>
  );
}
