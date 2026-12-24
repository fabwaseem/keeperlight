// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

import { getCurrentWindow } from "@tauri-apps/api/window";
import { ipc } from "./ipc";
import { LABELS, NO_FILTER } from "./order";
import {
  changeSettings,
  changeView,
  closeFolder,
  comparePanes,
  fail,
  keepBest,
  nextFace,
  notify,
  openFolder,
  openPanel,
  pickShortlist,
  redo,
  selectAll,
  selectNone,
  setFilter,
  setLabel,
  setPick,
  setStars,
  show,
  startCompare,
  step,
  stepGroup,
  swapPane,
  targets,
  toggle,
  toggleStack,
  toggleZoom,
  undo,
  useStore,
  viewOf,
} from "./store";

export interface Command {
  id: string;
  group: "Cull" | "Move around" | "View" | "Folder" | "App";
  label: string;
  /** First entry is shown; all of them work. Format: "Ctrl+Shift+Z", "ArrowLeft", "P". */
  keys: string[];
  run: () => void;
  when?: () => boolean;
  /** Culling keys make the interface fade. */
  cull?: boolean;
}

const s = useStore.getState;
const open = () => s().phase === "ready" && s().order.length > 0;
const comparing = () => open() && s().view === "compare";
const viewing = () => open() && (s().view === "loupe" || s().view === "compare");
/** Set by the grid so arrow keys know how many frames one row holds. */
export const gridShape = { columns: 1 };

export async function chooseFolder() {
  const p = await ipc.pickFolder("Open a folder or card").catch(fail);
  if (p) openFolder(p);
}
export async function openSample() {
  try {
    openFolder(await ipc.sampleFolder());
  } catch (e) {
    fail(e);
  }
}
async function undoMove() {
  try {
    const r = await ipc.undoMove();
    notify(
      `${r.restored} files moved back.${r.problems.length ? ` ${r.problems[0]}` : ""}`,
      r.problems.length ? "error" : "info",
    );
    const f = s().folder;
    if (f) openFolder(f);
  } catch (e) {
    fail(e);
  }
}
const vertical = (n: 1 | -1) => () => {
  if (s().view === "grid") step(n * gridShape.columns);
  else if (s().view === "compare") swapPane(n);
  else stepGroup(n);
};
const fullscreen = async () => {
  const w = getCurrentWindow();
  await w.setFullscreen(!(await w.isFullscreen()));
};

export const COMMANDS: Command[] = [
  { id: "pick", group: "Cull", label: "Pick", keys: ["P"], run: () => setPick(1), when: open, cull: true },
  {
    id: "reject",
    group: "Cull",
    label: "Reject",
    keys: ["X"],
    run: () => setPick(-1),
    when: open,
    cull: true,
  },
  {
    id: "keepbest",
    group: "Cull",
    label: "Keep this one, reject the rest of the burst",
    keys: ["Shift+P"],
    run: keepBest,
    when: open,
  },
  {
    id: "unflag",
    group: "Cull",
    label: "Clear pick or reject",
    keys: ["U"],
    run: () => setPick(0),
    when: open,
    cull: true,
  },
  ...[1, 2, 3, 4, 5].map(
    (n): Command => ({
      id: `star${n}`,
      group: "Cull",
      label: n === 1 ? "1 star" : `${n} stars`,
      keys: [`${n}`],
      run: () => setStars(n),
      when: open,
      cull: true,
    }),
  ),
  {
    id: "star0",
    group: "Cull",
    label: "No stars",
    keys: ["0"],
    run: () => setStars(0),
    when: open,
    cull: true,
  },
  ...LABELS.map(
    (l, i): Command => ({
      id: `label${l}`,
      group: "Cull",
      label: `${l} label`,
      keys: [["6", "7", "8", "9", "-"][i]],
      run: () => setLabel(l),
      when: open,
      cull: true,
    }),
  ),
  { id: "undo", group: "Cull", label: "Undo", keys: ["Ctrl+Z"], run: undo, when: () => s().undo.length > 0 },
  {
    id: "redo",
    group: "Cull",
    label: "Redo",
    keys: ["Ctrl+Shift+Z", "Ctrl+Y"],
    run: redo,
    when: () => s().redo.length > 0,
  },

  {
    id: "next",
    group: "Move around",
    label: "Next frame or pane",
    keys: ["ArrowRight"],
    run: () => step(1),
    when: open,
    cull: true,
  },
  {
    id: "prev",
    group: "Move around",
    label: "Previous frame or pane",
    keys: ["ArrowLeft"],
    run: () => step(-1),
    when: open,
    cull: true,
  },
  {
    id: "down",
    group: "Move around",
    label: "Next burst, row or swap frame",
    keys: ["ArrowDown"],
    run: vertical(1),
    when: open,
    cull: true,
  },
  {
    id: "up",
    group: "Move around",
    label: "Previous burst, row or swap frame",
    keys: ["ArrowUp"],
    run: vertical(-1),
    when: open,
    cull: true,
  },
  {
    id: "extendNext",
    group: "Move around",
    label: "Extend selection forward",
    keys: ["Shift+ArrowRight"],
    run: () => step(1, true),
    when: open,
  },
  {
    id: "extendPrev",
    group: "Move around",
    label: "Extend selection back",
    keys: ["Shift+ArrowLeft"],
    run: () => step(-1, true),
    when: open,
  },
  {
    id: "first",
    group: "Move around",
    label: "First frame",
    keys: ["Home"],
    run: () => step(-1e9),
    when: () => open() && !comparing(),
  },
  {
    id: "last",
    group: "Move around",
    label: "Last frame",
    keys: ["End"],
    run: () => step(1e9),
    when: () => open() && !comparing(),
  },
  { id: "all", group: "Move around", label: "Select all", keys: ["Ctrl+A"], run: selectAll, when: open },
  {
    id: "nothing",
    group: "Move around",
    label: "Clear selection",
    keys: ["Ctrl+D"],
    run: selectNone,
    when: () => open() && s().selected.size > 0,
  },

  { id: "grid", group: "View", label: "Contact sheet", keys: ["G"], run: () => show("grid"), when: open },
  {
    id: "loupe",
    group: "View",
    label: "Single frame",
    keys: ["E", "Enter"],
    run: () => show("loupe"),
    when: open,
  },
  { id: "compare", group: "View", label: "Compare", keys: ["C"], run: () => startCompare(), when: open },
  ...[2, 3, 4].map(
    (n): Command => ({
      id: `panes${n}`,
      group: "View",
      label: `Compare ${n} frames`,
      keys: [`Alt+${n}`],
      run: () => (comparing() ? comparePanes(n) : startCompare(n)),
      when: open,
    }),
  ),
  {
    id: "linked",
    group: "View",
    label: "Link zoom and pan",
    keys: ["L"],
    run: () => toggle("linked"),
    when: comparing,
  },
  {
    id: "faces",
    group: "View",
    label: "Faces of the burst side by side",
    keys: ["V"],
    run: () => show("faces"),
    when: open,
  },
  {
    id: "nextface",
    group: "View",
    label: "Next face at 100%",
    keys: ["N"],
    run: () => void nextFace(1),
    when: open,
  },
  {
    id: "prevface",
    group: "View",
    label: "Previous face at 100%",
    keys: ["Shift+N"],
    run: () => void nextFace(-1),
    when: open,
  },
  {
    id: "day",
    group: "View",
    label: "Shortlist of the whole day",
    keys: ["D"],
    run: () => show("day"),
    when: open,
  },
  {
    id: "picklist",
    group: "Cull",
    label: "Pick everything on the shortlist",
    keys: ["Ctrl+Enter"],
    run: pickShortlist,
    when: () => open() && s().view === "day",
  },
  { id: "zoom", group: "View", label: "Fit or 100%", keys: ["Space", "Z"], run: toggleZoom, when: viewing },
  {
    id: "peaking",
    group: "View",
    label: "Focus peaking",
    keys: ["F"],
    run: () => toggle("peaking"),
    when: viewing,
  },
  {
    id: "clipping",
    group: "View",
    label: "Clipping warning",
    keys: ["J"],
    run: () => toggle("clipping"),
    when: viewing,
  },
  {
    id: "info",
    group: "View",
    label: "Info panel",
    keys: ["I"],
    run: () => changeView({ info: !viewOf(s()).info }),
    when: open,
  },
  {
    id: "filters",
    group: "View",
    label: "Filter bar",
    keys: ["\\"],
    run: () => changeView({ filters: !viewOf(s()).filters }),
    when: open,
  },
  {
    id: "stack",
    group: "View",
    label: "Stack bursts",
    keys: ["S"],
    run: () => changeView({ stacked: !viewOf(s()).stacked }),
    when: open,
  },
  {
    id: "openstack",
    group: "View",
    label: "Open or close this burst",
    keys: ["B"],
    run: () => {
      const id = s().current;
      if (id !== null) toggleStack(id);
    },
    when: () => open() && viewOf(s()).stacked,
  },
  {
    id: "missed",
    group: "View",
    label: "Only moments without a pick",
    keys: ["M"],
    run: () => setFilter({ missed: !s().filter.missed }),
    when: () => s().phase === "ready" && s().frames.length > 0,
  },
  {
    id: "clear",
    group: "View",
    label: "Clear filter",
    keys: ["Ctrl+\\"],
    run: () => setFilter(NO_FILTER),
    when: () => s().phase === "ready",
  },
  {
    id: "fullscreen",
    group: "View",
    label: "Full screen",
    keys: ["F11"],
    run: () => void fullscreen().catch(fail),
  },

  { id: "open", group: "Folder", label: "Open folder", keys: ["Ctrl+O"], run: () => void chooseFolder() },
  {
    id: "ingest",
    group: "Folder",
    label: "Copy from card",
    keys: ["Ctrl+I"],
    run: () => openPanel("ingest"),
  },
  {
    id: "export",
    group: "Folder",
    label: "Export, copy or move",
    keys: ["Ctrl+E"],
    run: () => openPanel("export"),
    when: open,
  },
  {
    id: "clocks",
    group: "Folder",
    label: "Match camera clocks",
    keys: [],
    run: () => openPanel("clocks"),
    when: () => s().phase === "ready" && s().frames.length > 0,
  },
  {
    id: "undomove",
    group: "Folder",
    label: "Undo last move of files",
    keys: [],
    run: () => void undoMove(),
    when: () => !!s().info?.canUndoMove,
  },
  {
    id: "reveal",
    group: "Folder",
    label: "Show in Explorer",
    keys: ["Ctrl+R"],
    run: () => void ipc.reveal(targets()[0]).catch(fail),
    when: open,
  },
  { id: "sample", group: "Folder", label: "Open the sample shoot", keys: [], run: () => void openSample() },
  {
    id: "reload",
    group: "Folder",
    label: "Read the folder again",
    keys: ["F5"],
    run: () => {
      const f = s().folder;
      if (f) openFolder(f);
    },
    when: () => s().phase === "ready",
  },
  {
    id: "close",
    group: "Folder",
    label: "Close folder",
    keys: ["Ctrl+W"],
    run: closeFolder,
    when: () => s().phase === "ready",
  },

  {
    id: "palette",
    group: "App",
    label: "Command palette",
    keys: ["Ctrl+K"],
    run: () => openPanel("palette"),
  },
  {
    id: "shortcuts",
    group: "App",
    label: "Keyboard shortcuts",
    keys: ["?", "F1"],
    run: () => openPanel("shortcuts"),
  },
  { id: "settings", group: "App", label: "Settings", keys: ["Ctrl+,"], run: () => openPanel("settings") },
  {
    id: "advance",
    group: "App",
    label: "Auto-advance after a mark",
    keys: ["A"],
    run: () => {
      const on = !s().settings.autoAdvance;
      changeSettings({ autoAdvance: on });
      notify(on ? "Auto-advance is on." : "Auto-advance is off.");
    },
  },
  {
    id: "dark",
    group: "App",
    label: "Dark appearance",
    keys: [],
    run: () => changeSettings({ theme: "dark" }),
  },
  {
    id: "light",
    group: "App",
    label: "Light appearance",
    keys: [],
    run: () => changeSettings({ theme: "light" }),
  },
];

const BY_KEY = new Map(COMMANDS.flatMap((c) => c.keys.map((k) => [k, c] as const)));

/** "Ctrl+Shift+Z" for an event. Letters use the typed character, so AZERTY and Dvorak work. */
export function keyName(
  e: Pick<KeyboardEvent, "key" | "code" | "ctrlKey" | "shiftKey" | "altKey" | "metaKey">,
) {
  let k = e.key === " " ? "Space" : e.key.length === 1 ? e.key.toUpperCase() : e.key;
  // Digit keys keep their number whatever the layout or Shift state does to them.
  if (/^(Digit|Numpad)\d$/.test(e.code)) k = e.code.slice(-1);
  const symbol = k.length === 1 && !/[A-Z0-9]/.test(k);
  return [(e.ctrlKey || e.metaKey) && "Ctrl", e.altKey && "Alt", e.shiftKey && !symbol && "Shift", k]
    .filter(Boolean)
    .join("+");
}
export const commandFor = (e: KeyboardEvent) => BY_KEY.get(keyName(e));
export const runCommand = (id: string) => COMMANDS.find((c) => c.id === id)?.run();

const NICE: Record<string, string> = { ArrowLeft: "←", ArrowRight: "→", ArrowUp: "↑", ArrowDown: "↓" };
export const showKey = (k: string) => k.replace(/Arrow\w+/, (a) => NICE[a] ?? a);
