// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

import { create } from "zustand";
import { plural } from "./format";
import {
  type Face,
  type FieldItem,
  type Fields,
  type FolderEvent,
  type Frame,
  type Info,
  ipc,
  type Mark,
  message,
  type Pick,
  type Proposal,
  type Settings,
  type ViewState,
} from "./ipc";
import {
  buildOrder,
  type Filter,
  indexGroups,
  isFiltered,
  labelColour,
  NO_FILTER,
  type Sort,
  settle,
  sharpest,
} from "./order";
import { momentAt, neighbour, proposed, replacement } from "./shortlist";

export type SettingsTab = "General" | "Culling" | "Templates" | "Codes" | "About";
export type View = "grid" | "loupe" | "compare" | "faces" | "day";
export type Panel = "settings" | "ingest" | "export" | "palette" | "shortcuts" | "clocks" | null;
export interface Zoom {
  /** null fits the picture; otherwise screen pixels per picture pixel. */
  scale: number | null;
  x: number;
  y: number;
}
export const FIT: Zoom = { scale: null, x: 0.5, y: 0.5 };
export interface Note {
  id: number;
  tone: "info" | "error";
  text: string;
  action?: { label: string; run: () => void };
  /** Milliseconds it stays. Runs only while the message is shown and not held. */
  left: number;
}
type Change =
  | { kind: "marks"; before: Mark[]; after: Mark[]; current: number | null }
  | { kind: "fields"; before: FieldItem[]; after: FieldItem[] };

interface State {
  info: Info | null;
  settings: Settings;
  generation: number;
  folder: string | null;
  phase: "start" | "opening" | "ready";
  openError: { path: string; text: string } | null;
  frames: Frame[];
  groups: number[][];
  /** Times and first bursts are known. */
  grouped: boolean;
  /** Frames not looked at yet. */
  left: number;
  groupOf: Map<number, number>;
  best: Set<number>;
  read: { done: number; total: number };
  analysed: { done: number; total: number };
  order: number[];
  stacks: Map<number, number>;
  openStacks: Set<number>;
  filter: Filter;
  current: number | null;
  selected: Set<number>;
  view: View;
  compare: number[];
  linked: boolean;
  zoom: Zoom;
  /** Per-frame zoom while compare is unlinked. */
  zooms: Record<number, Zoom>;
  peaking: boolean;
  clipping: boolean;
  forward: boolean;
  faded: boolean;
  panel: Panel;
  settingsTab: SettingsTab;
  notes: Note[];
  undo: Change[];
  redo: Change[];
  sidecarErrors: Map<number, string>;
  faces: Map<number, Face[]>;
  fieldsVersion: number;
  shortlist: Proposal | null;
  /** About how many frames the shortlist should have. */
  want: number;
  /** Looking for faces in the whole folder. */
  scan: { done: number; total: number; running: boolean };
}

const DEFAULTS: Settings = {
  theme: "system",
  cacheMb: 1024,
  thumbsGb: 2,
  writeSidecars: true,
  labelSet: "adobe",
  autoAdvance: true,
  subfolders: true,
  fade: true,
  burstMs: 1500,
  similarMs: 60000,
  distance: 16,
  view: {},
};

export const useStore = create<State>(() => ({
  info: null,
  settings: DEFAULTS,
  generation: 0,
  folder: null,
  phase: "start",
  openError: null,
  frames: [],
  groups: [],
  grouped: false,
  left: 0,
  groupOf: new Map(),
  best: new Set(),
  read: { done: 0, total: 0 },
  analysed: { done: 0, total: 0 },
  order: [],
  stacks: new Map(),
  openStacks: new Set(),
  filter: NO_FILTER,
  current: null,
  selected: new Set(),
  view: "loupe",
  compare: [],
  linked: true,
  zoom: FIT,
  zooms: {},
  peaking: false,
  clipping: false,
  forward: true,
  faded: false,
  panel: null,
  settingsTab: "General",
  notes: [],
  undo: [],
  redo: [],
  sidecarErrors: new Map(),
  faces: new Map(),
  fieldsVersion: 0,
  shortlist: null,
  want: 0,
  scan: { done: 0, total: 0, running: false },
}));
const get = useStore.getState;
const set = useStore.setState;

export const viewOf = (s: { settings: Settings }) => ({
  info: s.settings.view.info ?? true,
  filters: s.settings.view.filters ?? true,
  strip: s.settings.view.strip ?? 128,
  thumb: s.settings.view.thumb ?? 208,
  infoWidth: Math.max(272, s.settings.view.infoWidth ?? 288),
  sort: (s.settings.view.sort ?? "time") as Sort,
  stacked: s.settings.view.stacked ?? false,
});

/* ---------- Notices ---------- */

let noteId = 0;
export function notify(text: string, tone: Note["tone"] = "info", action?: Note["action"]) {
  const id = ++noteId;
  const left = tone === "error" ? 12000 : action ? 8000 : 4000;
  // One message shows at a time. A newer one replaces it, but an unread error or an unused Undo comes back.
  const waiting = (n: Note) => (n.tone === "error" || n.action?.label === "Undo") && n.text !== text;
  set((s) => ({ notes: [...s.notes.filter(waiting).slice(-2), { id, tone, text, action, left }] }));
}
export const dismiss = (id: number) => set((s) => ({ notes: s.notes.filter((n) => n.id !== id) }));
export const fail = (e: unknown) => notify(message(e), "error");

/* ---------- Settings ---------- */

let saving: ReturnType<typeof setTimeout> | undefined;
export function changeSettings(p: Partial<Settings>) {
  set((s) => ({ settings: { ...s.settings, ...p } }));
  clearTimeout(saving);
  saving = setTimeout(() => ipc.saveSettings(get().settings).catch(fail), 250);
}
export function changeView(p: Partial<ViewState>) {
  changeSettings({ view: { ...get().settings.view, ...p } });
  if ("sort" in p || "stacked" in p) {
    set({ openStacks: new Set() });
    reorder();
  }
}
export async function refreshInfo() {
  const info = await ipc.info();
  set({ info, settings: { ...DEFAULTS, ...info.settings } });
  return info;
}

/* ---------- Folder ---------- */

export async function openFolder(path: string) {
  set({
    phase: "opening",
    openError: null,
    folder: path,
    frames: [],
    groups: [],
    grouped: false,
    left: 0,
    groupOf: new Map(),
    best: new Set(),
    order: [],
    stacks: new Map(),
    openStacks: new Set(),
    filter: NO_FILTER,
    current: null,
    selected: new Set(),
    compare: [],
    zoom: FIT,
    zooms: {},
    undo: [],
    redo: [],
    sidecarErrors: new Map(),
    faces: new Map(),
    read: { done: 0, total: 0 },
    analysed: { done: 0, total: 0 },
    panel: null,
    shortlist: null,
    want: 0,
    scan: { done: 0, total: 0, running: false },
    view: get().view === "grid" ? "grid" : "loupe",
  });
  try {
    await ipc.openFolder(path, onFolder);
  } catch (e) {
    set({ phase: "start", folder: null, openError: { path, text: message(e) } });
  }
}
export function closeFolder() {
  set({ phase: "start", folder: null, frames: [], order: [], current: null, view: "loupe" });
  refreshInfo().catch(fail);
}

function onFolder(e: FolderEvent) {
  if (e.type === "listed") {
    set({
      generation: e.generation,
      frames: e.frames,
      folder: e.folder,
      phase: "ready",
      read: { done: 0, total: e.frames.length },
    });
    reorder();
  } else if (e.type === "read") {
    set((s) => {
      const frames = s.frames.slice();
      for (const f of e.frames) {
        // Marks made while files were still being read win over what the read saw.
        const old = frames[f.id];
        frames[f.id] = touched.has(f.id)
          ? { ...f, rating: old.rating, pick: old.pick, label: old.label, sharp: f.sharp ?? old.sharp }
          : f;
      }
      return { frames, read: { done: e.done, total: e.total } };
    });
    // Until the user has moved, stay on the first frame however the order changes.
    const settled = get().current !== get().order[0];
    reorder();
    if (!settled) set((s) => ({ current: s.order[0] ?? null }));
    if (e.done === e.total) {
      touched.clear();
      if (!settled) resume();
    }
  } else if (e.type === "analysed") {
    set((s) => {
      const frames = s.frames.slice();
      for (const [id, sharp] of e.items) frames[id] = { ...frames[id], sharp };
      for (const [id, error] of e.failed) frames[id] = { ...frames[id], error: frames[id].error ?? error };
      return { frames, analysed: { done: e.done, total: e.total } };
    });
  } else {
    set((s) => ({
      groups: e.groups,
      grouped: true,
      left: e.left,
      groupOf: indexGroups(e.groups),
      best: sharpest(s.frames, e.groups),
      openStacks: new Set(),
    }));
    if (viewOf(get()).stacked) reorder();
    if (get().view === "day") refreshShortlist();
  }
}
const touched = new Set<number>();

/* ---------- Order, filter, selection ---------- */

export function reorder() {
  set((s) => {
    const v = viewOf(s);
    const o = buildOrder(s.frames, s.groups, s.filter, v.sort, v.stacked, s.openStacks);
    // The faces view shows whole bursts, also frames that a stack or filter keeps out of the list.
    const beside =
      s.view === "faces" && s.current !== null && !o.ids.includes(s.current)
        ? o.ids.some((i) => s.groupOf.has(i) && s.groupOf.get(i) === s.groupOf.get(s.current ?? -1))
        : false;
    // The shortlist covers the whole folder, whatever the list shows.
    const current =
      beside || (s.view === "day" && s.current !== null) ? s.current : settle(s.order, o.ids, s.current);
    const ok = new Set(o.ids);
    const selected = new Set([...s.selected].filter((i) => ok.has(i)));
    const compare = s.compare.filter((i) => ok.has(i));
    return {
      order: o.ids,
      stacks: o.stacks,
      current,
      selected,
      compare,
      view: s.view === "compare" && compare.length < 2 ? "loupe" : s.view,
    };
  });
}
export function setFilter(p: Partial<Filter>) {
  set((s) => ({ filter: { ...s.filter, ...p } }));
  reorder();
}
export function toggleStack(id: number) {
  const s = get();
  const g = s.groupOf.get(id);
  if (g === undefined) return;
  const open = new Set(s.openStacks);
  if (!open.delete(g)) open.add(g);
  set({ openStacks: open });
  reorder();
}

export function go(id: number, mode: "one" | "extend" | "toggle" = "one") {
  set((s) => {
    const from = s.current === null ? -1 : s.order.indexOf(s.current);
    const to = s.order.indexOf(id);
    let selected = new Set<number>();
    if (mode === "toggle") {
      selected = new Set(s.selected);
      if (!selected.size && s.current !== null) selected.add(s.current);
      if (!selected.delete(id)) selected.add(id);
    } else if (mode === "extend" && from >= 0) {
      selected = new Set(s.selected);
      const [a, b] = from < to ? [from, to] : [to, from];
      for (let i = a; i <= b; i++) selected.add(s.order[i]);
    }
    return { current: id, selected, forward: to >= from };
  });
}
export function step(n: number, extend = false) {
  const s = get();
  if (s.view === "compare") {
    const i = s.compare.indexOf(s.current ?? -1);
    const to = s.compare[(i + n + s.compare.length) % s.compare.length];
    if (to !== undefined) set({ current: to });
    return;
  }
  if (s.view === "faces" && !extend) {
    const cols = faceFrames(s);
    const to = cols[cols.indexOf(s.current ?? -1) + n];
    if (to !== undefined) set({ current: to });
    else if (Math.abs(n) === 1) stepGroup(n as 1 | -1);
    return;
  }
  if (s.view === "day") {
    const to = neighbour(proposed(s.shortlist), s.frames, s.current, n);
    if (to !== undefined) set({ current: to });
    return;
  }
  const i = s.current === null ? 0 : s.order.indexOf(s.current);
  const to = s.order[Math.min(s.order.length - 1, Math.max(0, i + n))];
  if (to !== undefined && to !== s.current) go(to, extend ? "extend" : "one");
}
/** Where each folder was left, so a long cull can go on tomorrow. */
let leaving: ReturnType<typeof setTimeout> | undefined;
useStore.subscribe((s, old) => {
  if (s.current === old.current || s.current === null || !s.folder || s.phase !== "ready") return;
  const { folder } = s;
  const f = s.frames[s.current];
  if (!f || s.read.done < s.read.total) return;
  const at = f.folder ? `${f.folder}|${f.name}` : f.name;
  clearTimeout(leaving);
  leaving = setTimeout(() => {
    const kept = Object.entries(get().settings.view.places ?? {}).filter(([k]) => k !== folder);
    changeView({ places: Object.fromEntries([...kept.slice(-29), [folder, at]]) });
  }, 1500);
});
function resume() {
  const s = get();
  const at = s.settings.view.places?.[s.folder ?? ""];
  if (!at) return;
  const f = s.frames.find((x) => (x.folder ? `${x.folder}|${x.name}` : x.name) === at);
  if (f && s.order.includes(f.id) && s.order[0] !== f.id) {
    set({ current: f.id });
    notify("Back where you left off.", "info", { label: "Go to the start", run: () => step(-1e9) });
  }
}

/** First frame of the next or previous burst. */
export function stepGroup(n: 1 | -1) {
  const s = get();
  if (s.current === null) return;
  if (s.view === "day") {
    const all = s.shortlist?.moments ?? [];
    const m = all[momentAt(all, s.current) + n];
    if (m) set({ current: m.chosen[0]?.id ?? m.ids[0] });
    return;
  }
  const key = (id: number) => s.groupOf.get(id) ?? `f${id}`;
  const here = key(s.current);
  let i = s.order.indexOf(s.current);
  if (i < 0) i = s.order.findIndex((x) => key(x) === here);
  while (i >= 0 && i < s.order.length && key(s.order[i]) === here) i += n;
  if (i < 0 || i >= s.order.length) return;
  if (n < 0) while (i > 0 && key(s.order[i - 1]) === key(s.order[i])) i--;
  go(s.order[i]);
}
export const selectAll = () => set((s) => ({ selected: new Set(s.order) }));
export const selectNone = () => set({ selected: new Set() });

/** Frames an action applies to: the selection, or the current frame. */
export function targets(): number[] {
  const s = get();
  if (s.view !== "compare" && s.view !== "faces" && s.view !== "day" && s.selected.size)
    return s.order.filter((i) => s.selected.has(i));
  return s.current === null ? [] : [s.current];
}

/* ---------- Views ---------- */

export function show(view: View) {
  const s = get();
  if (!s.order.length) return;
  if (view === "compare") {
    startCompare();
    return;
  }
  if (view === "day") {
    openDay();
    return;
  }
  const from = s.view;
  set({ view, faded: false });
  // A frame reached through the shortlist may be hidden in a stack.
  if (from === "day" && s.current !== null && !s.order.includes(s.current)) toggleStack(s.current);
}
export function startCompare(count = 2) {
  const s = get();
  if (s.current === null) return;
  let ids = s.selected.size > 1 ? s.order.filter((i) => s.selected.has(i)).slice(0, 4) : [];
  if (ids.length < 2) {
    const i = Math.max(0, Math.min(s.order.indexOf(s.current), s.order.length - count));
    ids = s.order.slice(i, i + count);
  }
  if (ids.length < 2) {
    notify("Compare needs at least two frames. Clear the filter or select more.");
    return;
  }
  set({ view: "compare", compare: ids, current: ids.includes(s.current) ? s.current : ids[0], zooms: {} });
}
export function comparePanes(n: number) {
  const s = get();
  let ids = s.compare.slice(0, n);
  const last = s.order.indexOf(ids[ids.length - 1]);
  for (const id of [...s.order.slice(last + 1), ...s.order.slice(0, last + 1).reverse()]) {
    if (ids.length >= n) break;
    if (!ids.includes(id)) ids = [...ids, id];
  }
  if (ids.length > 1)
    set({ compare: ids, current: ids.includes(s.current ?? -1) ? s.current : ids[0], selected: new Set() });
}
/** Puts the next frame not on screen into the active pane. */
export function swapPane(dir: 1 | -1) {
  const s = get();
  if (s.current === null) return;
  let i = s.order.indexOf(s.current) + dir;
  while (s.compare.includes(s.order[i])) i += dir;
  const id = s.order[i];
  if (id === undefined) return;
  set({ compare: s.compare.map((c) => (c === s.current ? id : c)), current: id, selected: new Set() });
}
export const setZoom = (z: Zoom, id?: number) =>
  set((s) =>
    s.view === "compare" && !s.linked && id !== undefined ? { zooms: { ...s.zooms, [id]: z } } : { zoom: z },
  );
export const zoomOf = (s: State, id: number): Zoom =>
  s.view === "compare" && !s.linked ? (s.zooms[id] ?? s.zoom) : s.zoom;
export function toggleZoom() {
  const s = get();
  const z = zoomOf(s, s.current ?? -1);
  setZoom({ ...z, scale: z.scale === null ? 1 : null }, s.current ?? undefined);
}
export const toggle = (k: "peaking" | "clipping" | "linked") =>
  set((s) => (k === "linked" ? { linked: !s.linked, zooms: {} } : ({ [k]: !s[k] } as Partial<State>)));
export const openPanel = (panel: Panel) => set({ panel, faded: false });
export const openSettings = (settingsTab: SettingsTab) =>
  set({ settingsTab, panel: "settings", faded: false });
export const setFaded = (faded: boolean) => {
  if (get().faded !== faded) set({ faded });
};

/* ---------- Marks ---------- */

const markOf = (f: Frame): Mark => ({ id: f.id, rating: f.rating, pick: f.pick, label: f.label });

function applyMarks(items: Mark[]) {
  const s = get();
  const frames = s.frames.slice();
  for (const m of items) {
    frames[m.id] = { ...frames[m.id], rating: m.rating, pick: m.pick, label: m.label };
    if (s.read.done < s.read.total) touched.add(m.id);
  }
  set({ frames });
  const saved = ipc.setMarks(s.generation, items);
  if (s.view === "day") saved.then(refreshShortlist, () => {});
  return saved;
}

export function mark(p: Partial<Omit<Mark, "id">>, advance = false) {
  const s = get();
  const ids = targets();
  if (!ids.length) return;
  const before = ids.map((i) => markOf(s.frames[i]));
  const after = before.map((m) => ({ ...m, ...p }));
  if (JSON.stringify(before) !== JSON.stringify(after)) {
    // An older notice offering "Undo" would now take back this mark instead.
    set((x) => ({ notes: x.notes.filter((n) => n.action?.run !== undo) }));
    set({ undo: [...s.undo.slice(-199), { kind: "marks", before, after, current: s.current }], redo: [] });
    applyMarks(after).catch((e) => {
      set((x) => {
        const frames = x.frames.slice();
        for (const m of before) frames[m.id] = { ...frames[m.id], ...m };
        return { frames, undo: x.undo.slice(0, -1) };
      });
      fail(e);
    });
  }
  const single = ids.length === 1 && s.view !== "compare" && s.view !== "faces" && s.view !== "day";
  if (s.view === "day" && advance && p.pick === 1 && s.settings.autoAdvance) step(1);
  if (advance && single && s.settings.autoAdvance) {
    // When the mark takes the frame out of a filtered list, its neighbour is already the current one.
    if (get().current === s.current) step(1);
  }
  const was = counts(s.frames).open;
  const now = counts(get().frames);
  if (was && !now.open)
    notify(`That was the last one. ${now.picks} picked, ${now.rejects} rejected.`, "info", {
      label: "Export picks",
      run: () => openPanel("export"),
    });
  const f = get().filter;
  if (f.picks.length || f.stars || f.labels.length || f.missed || viewOf(get()).sort === "rating") reorder();
}
/** Keeps the current frame and rejects the rest of its burst, then goes to the next burst. */
export function keepBest() {
  const s = get();
  const g = s.current === null ? undefined : s.groupOf.get(s.current);
  if (s.current === null || g === undefined) {
    notify("This frame is not part of a burst. Press P to pick it.");
    return;
  }
  const before = s.groups[g].map((i) => markOf(s.frames[i]));
  const after = before.map((m) => ({ ...m, pick: (m.id === s.current ? 1 : -1) as Pick }));
  set({ undo: [...s.undo.slice(-199), { kind: "marks", before, after, current: s.current }], redo: [] });
  applyMarks(after).catch(fail);
  if (s.view !== "compare") stepGroup(1);
  reorder();
  notify(`1 picked, ${after.length - 1} rejected.`, "info", { label: "Undo", run: undo });
}
export const setPick = (pick: Pick) => {
  const ids = targets();
  const same = pick !== 0 && ids.every((i) => get().frames[i].pick === pick);
  mark({ pick: same ? 0 : pick }, !same);
};
export const setStars = (rating: number) => mark({ rating }, true);
export function setLabel(name: string) {
  const same = targets().every((i) => labelColour(get().frames[i].label) === name);
  mark({ label: same ? "" : name });
}

/* ---------- Captions ---------- */

export async function saveFields(
  items: FieldItem[],
  o: { expand: boolean; appendKeywords: boolean; onlyEmpty: boolean },
) {
  try {
    const before = await ipc.setFields(get().generation, items, o);
    const after = await Promise.all(
      before.map(async (b) => {
        const now = await ipc.getFields(b.id);
        const fields: Fields = {};
        for (const k of Object.keys(b.fields)) fields[k] = now[k] ?? "";
        return { id: b.id, fields };
      }),
    );
    set((s) => ({
      undo: [...s.undo.slice(-199), { kind: "fields", before, after }],
      redo: [],
      fieldsVersion: s.fieldsVersion + 1,
    }));
    return true;
  } catch (e) {
    fail(e);
    return false;
  }
}

async function replay(c: Change, back: boolean) {
  if (c.kind === "marks") {
    // Move at once: waiting for the disk here would pull a fast user back a few frames later.
    const saved = applyMarks(back ? c.before : c.after);
    reorder();
    const to = c.current;
    if (to !== null && get().order.includes(to) && get().view !== "compare") set({ current: to });
    await saved;
  } else {
    await ipc.setFields(get().generation, back ? c.before : c.after, {
      expand: false,
      appendKeywords: false,
      onlyEmpty: false,
    });
    set((s) => ({ fieldsVersion: s.fieldsVersion + 1 }));
  }
}
/* ---------- Faces ---------- */

const looking = new Map<string, Promise<Face[]>>();
/** Finds the faces of one frame once; asking again costs nothing. */
export function loadFaces(id: number): Promise<Face[]> {
  const { faces, generation } = get();
  const have = faces.get(id);
  if (have) return Promise.resolve(have);
  const key = `${generation}/${id}`;
  let p = looking.get(key);
  if (!p) {
    p = ipc
      .faces(id)
      .then((f) => {
        if (get().generation === generation) set((s) => ({ faces: new Map(s.faces).set(id, f) }));
        return f;
      })
      .finally(() => looking.delete(key));
    looking.set(key, p);
  }
  return p;
}
/** Columns of the faces view: what is selected, else the burst, else the one frame. */
export function faceFrames(s: {
  selected: Set<number>;
  order: number[];
  current: number | null;
  groups: number[][];
  groupOf: Map<number, number>;
}): number[] {
  if (s.selected.size > 1) return s.order.filter((i) => s.selected.has(i)).slice(0, 40);
  if (s.current === null) return [];
  const g = s.groupOf.get(s.current);
  return g === undefined ? [s.current] : s.groups[g];
}
/** 100% on one face. From the faces view this opens the frame. */
export function lookAt(id: number, f: Face) {
  const s = get();
  const zoom = { scale: 1, x: f.x + f.w / 2, y: f.y + f.h / 2 };
  if (s.view === "faces" || s.view === "grid") set({ view: "loupe", current: id, zoom, zooms: {} });
  else setZoom(zoom, id);
}
/** Goes through the faces of the current frame at 100%, then back to the whole picture. */
export async function nextFace(n: 1 | -1) {
  const id = get().current;
  if (id === null) return;
  try {
    const list = (await loadFaces(id)).toSorted((a, b) => a.x + a.w / 2 - (b.x + b.w / 2));
    const s = get();
    if (s.current !== id) return;
    if (!list.length) {
      notify("No faces found in this frame.");
      return;
    }
    const z = zoomOf(s, id);
    const at =
      z.scale === null
        ? -1
        : list.findIndex((f) => Math.hypot(f.x + f.w / 2 - z.x, f.y + f.h / 2 - z.y) < 0.002);
    const to = at < 0 ? (n > 0 ? 0 : list.length - 1) : at + n;
    if (list[to]) lookAt(id, list[to]);
    else setZoom({ ...z, scale: null }, id);
  } catch (e) {
    fail(e);
  }
}

/* ---------- Shortlist ---------- */

const START = 1 / 6;
function openDay() {
  const s = get();
  const kept = s.settings.view.wants?.[s.folder ?? ""];
  // The shortlist is about the whole folder, so a filter would only hide what it talks about.
  if (isFiltered(s.filter)) setFilter(NO_FILTER);
  wished = !!(s.want || kept);
  set({
    view: "day",
    faded: false,
    selected: new Set(),
    want: s.want || kept || Math.max(1, Math.round(s.frames.length * START)),
  });
  refreshShortlist();
}
let asking = false;
let wished = false;
let again = false;
/** Only the newest question matters; while one is on its way, the next waits. */
export async function refreshShortlist() {
  if (asking) {
    again = true;
    return;
  }
  asking = true;
  const { generation } = get();
  try {
    do {
      again = false;
      const old = get().shortlist;
      const list = await ipc.shortlist(generation, get().want);
      if (get().generation !== generation) break;
      // Until the user chose a number, it is large enough for every moment to be in.
      if (!wished && list.moments.length > get().want) {
        wished = true;
        set({ want: Math.min(list.most, list.moments.length) });
        again = true;
        continue;
      }
      set((s) => ({ shortlist: list, current: replacement(old, list, s.frames, s.current) }));
    } while (again);
  } catch (e) {
    if (get().generation === generation) fail(e);
  } finally {
    asking = false;
    if (again) refreshShortlist();
  }
}
let keeping: ReturnType<typeof setTimeout> | undefined;
export function setWant(want: number) {
  const { folder } = get();
  wished = true;
  set({ want });
  refreshShortlist();
  clearTimeout(keeping);
  keeping = setTimeout(() => {
    const rest = Object.entries(get().settings.view.wants ?? {}).filter(([k]) => k !== folder);
    if (folder) changeView({ wants: Object.fromEntries([...rest.slice(-29), [folder, want]]) });
  }, 600);
}
/** Looks for faces in the whole folder. Goes on while culling elsewhere; what was found is kept. */
export async function scanFaces() {
  const { generation, scan } = get();
  if (scan.running) return;
  const mine = (p: Partial<State["scan"]>) =>
    get().generation === generation && set((s) => ({ scan: { ...s.scan, ...p } }));
  mine({ running: true });
  try {
    await ipc.scanFaces(generation, (p) => mine(p));
  } catch (e) {
    if (get().generation === generation) fail(e);
  }
  mine({ running: false });
  if (get().generation === generation && get().view === "day") refreshShortlist();
}
/** Turns the proposal into picks. Nothing else is touched, and one Undo takes all of it back. */
export function pickShortlist() {
  const s = get();
  const ids = proposed(s.shortlist).filter((i) => s.frames[i].pick === 0 && !s.frames[i].rating);
  if (!ids.length || s.left) return;
  const before = ids.map((i) => markOf(s.frames[i]));
  const after = before.map((m) => ({ ...m, pick: 1 as Pick }));
  set({ undo: [...s.undo.slice(-199), { kind: "marks", before, after, current: s.current }], redo: [] });
  applyMarks(after).catch((e) => {
    applyMarks(before).catch(() => {});
    fail(e);
  });
  reorder();
  notify(`${plural(ids.length, "frame")} picked. Nothing was rejected.`, "info", {
    label: "Undo",
    run: undo,
  });
}

/* ---------- Clocks ---------- */

/** Corrects whole cameras. Returns how many photos moved. */
export async function setClocks(clocks: Record<string, number>, write: boolean) {
  const moved = await ipc.setClocks(get().generation, clocks, write);
  set((s) => {
    const frames = s.frames.slice();
    for (const f of moved)
      frames[f.id] = {
        ...frames[f.id],
        clock: f.clock,
        shot: { ...frames[f.id].shot, taken: f.shot.taken },
      };
    return { frames, filter: { ...s.filter, from: null, to: null } };
  });
  reorder();
  if (get().view === "day") refreshShortlist();
  return moved.length;
}

export function undo() {
  const c = get().undo.at(-1);
  if (!c) return;
  set((s) => ({
    undo: s.undo.slice(0, -1),
    redo: [...s.redo, c],
    notes: s.notes.filter((n) => n.action?.run !== undo),
  }));
  replay(c, true).catch(fail);
}
export function redo() {
  const c = get().redo.at(-1);
  if (!c) return;
  set((s) => ({ redo: s.redo.slice(0, -1), undo: [...s.undo, c] }));
  replay(c, false).catch(fail);
}

export function sidecarResult(id: number | null, error: string | null) {
  if (id === null) return;
  const s = get();
  if (!error && !s.sidecarErrors.has(id)) return;
  const m = new Map(s.sidecarErrors);
  if (error) m.set(id, error);
  else m.delete(id);
  if (error && !s.sidecarErrors.size) notify(`${s.frames[id]?.name ?? "A frame"}: ${error}`, "error");
  set({ sidecarErrors: m });
}

export const counts = (frames: Frame[]) => {
  let open = 0;
  let picks = 0;
  let rejects = 0;
  for (const f of frames) {
    if (f.pick === 1) picks++;
    else if (f.pick === -1) rejects++;
    else if (!f.rating) open++;
  }
  return { picks, rejects, open };
};
