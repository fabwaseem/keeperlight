// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

// The one typed door to Rust. Types mirror src-tauri/src/commands and core/src/session.rs.
import { Channel, invoke } from "@tauri-apps/api/core";

export interface Shot {
  make: string | null;
  model: string | null;
  serial: string | null;
  lens: string | null;
  taken: number | null;
  shutter: number | null;
  aperture: number | null;
  iso: number | null;
  focal: number | null;
  width: number;
  height: number;
  orientation: number;
  adobeRgb: boolean;
}
export type Pick = -1 | 0 | 1;
export interface Frame {
  id: number;
  name: string;
  folder: string;
  size: number;
  raw: boolean;
  companion: string | null;
  shot: Shot;
  rating: number;
  pick: Pick;
  label: string;
  sharp: number | null;
  error: string | null;
  previewEdge: number;
  /** Milliseconds this app added to the camera's own time in `shot.taken`. */
  clock: number;
}
/** Place in the upright picture as shares of its width and height. Says where, never who. */
export interface Face {
  x: number;
  y: number;
  w: number;
  h: number;
  sharp: number;
  /** Opening of the wider eye, height by width. Null when the face is too small, turned or covered. */
  eyes: number | null;
}
/** Below this an eye reads as closed. The same number is in core/src/shortlist.rs. */
export const SHUT = 0.165;
export type Why = "yours" | "eyesOpen" | "sharpest" | "eyesClosed" | "only" | "alike" | "another";
export interface Chosen {
  id: number;
  why: Why;
  /** Size of the scene it was chosen from. */
  of: number;
}
export interface Moment {
  ids: number[];
  from: number | null;
  to: number | null;
  chosen: Chosen[];
  scenes: number;
  /** Some frames were not looked at yet; nothing is proposed here for now. */
  looking: boolean;
}
export type Gap =
  | { type: "quiet"; from: number; to: number }
  | { type: "numbers"; camera: number; after: number; before: number; first: number; last: number };
export interface Proposal {
  moments: Moment[];
  gaps: Gap[];
  chosen: number;
  yours: number;
  most: number;
}
export type FolderEvent =
  | { type: "listed"; generation: number; folder: string; frames: Frame[] }
  | { type: "read"; frames: Frame[]; done: number; total: number }
  | {
      type: "analysed";
      items: [number, number][];
      failed: [number, string][];
      done: number;
      total: number;
    }
  | { type: "groups"; groups: number[][]; left: number };

export interface Settings {
  theme: "system" | "dark" | "light";
  cacheMb: number;
  thumbsGb: number;
  writeSidecars: boolean;
  labelSet: "adobe" | "bridge";
  autoAdvance: boolean;
  subfolders: boolean;
  fade: boolean;
  burstMs: number;
  similarMs: number;
  distance: number;
  view: ViewState;
}
/** Interface state remembered between launches. */
export interface ViewState {
  info?: boolean;
  filters?: boolean;
  strip?: number;
  thumb?: number;
  infoWidth?: number;
  sort?: string;
  stacked?: boolean;
  places?: Record<string, string>;
  /** How many frames the shortlist of a folder should have. */
  wants?: Record<string, number>;
  export?: Partial<ExportOptions>;
  ingest?: Partial<IngestOptions>;
}
export interface Recent {
  path: string;
  opened: number;
  frames: number;
  available: boolean;
}
export interface Info {
  version: string;
  dataDir: string;
  cacheDir: string;
  settings: Settings;
  recents: Recent[];
  rawHelper: boolean;
  updates: boolean;
  canUndoMove: boolean;
  launch: string | null;
}
export interface Mark {
  id: number;
  rating: number;
  pick: Pick;
  label: string;
}
export type Fields = Record<string, string | string[]>;
export interface FieldItem {
  id: number;
  fields: Fields;
}
export interface Histogram {
  r: number[];
  g: number[];
  b: number[];
  shadows: number;
  highlights: number;
}
export interface Volume {
  path: string;
  label: string;
  camera: boolean;
}
export interface IngestOptions {
  source: string;
  dest: string;
  second: string | null;
  folder: string;
  name: string;
  job: string;
  start: number;
  skipKnown: boolean;
  fields: Fields;
}
export interface IngestPreview {
  shots: number;
  files: number;
  bytes: number;
  known: number;
  first: string | null;
  last: string | null;
  examples: [string, string][];
  open: string;
  problems: string[];
}
export interface IngestProgress {
  done: number;
  total: number;
  bytes: number;
  totalBytes: number;
  name: string;
}
export interface IngestReport {
  copied: number;
  files: number;
  bytes: number;
  alreadyThere: number;
  failed: [string, string][];
  cancelled: boolean;
  open: string;
}
export type ExportMode = "copy" | "move" | "jpeg";
export interface ExportOptions {
  ids: number[];
  mode: ExportMode;
  dest: string;
  name: string;
  job: string;
  start: number;
  edge: number;
  quality: number;
  metadata: boolean;
}
export interface ExportReport {
  done: number;
  failed: [string, string][];
  cancelled: boolean;
}
export interface Step {
  done: number;
  total: number;
  name: string;
}

function channel<T>(f: (v: T) => void) {
  const c = new Channel<T>();
  c.onmessage = f;
  return c;
}

export const ipc = {
  info: () => invoke<Info>("app_info"),
  saveSettings: (settings: Settings) => invoke<void>("save_settings", { settings }),
  getNote: (key: "templates" | "codes") => invoke<string | null>("get_note", { key }),
  setNote: (key: "templates" | "codes", value: string) => invoke<void>("set_note", { key, value }),
  pickFolder: (title: string) => invoke<string | null>("pick_folder", { title }),
  pickTextFile: (title: string) => invoke<string | null>("pick_text_file", { title }),
  exportData: () => invoke<string | null>("export_data"),
  openPlace: (place: "data" | "website" | "source") => invoke<void>("open_place", { place }),
  clearThumbnails: () => invoke<void>("clear_thumbnails"),
  cacheStats: () => invoke<{ bytes: number; budget: number; fits: number; fulls: number }>("cache_stats"),
  cancelTask: () => invoke<void>("cancel_task"),
  checkUpdate: () => invoke<string | null>("check_update"),
  installUpdate: () => invoke<void>("install_update"),
  setMaxButton: (r: { x: number; y: number; w: number; h: number }) => invoke<void>("set_max_button", r),

  openFolder: (path: string, on: (e: FolderEvent) => void) =>
    invoke<void>("open_folder", { path, onEvent: channel(on) }),
  forgetRecent: (path: string) => invoke<void>("forget_recent", { path }),
  sampleFolder: () => invoke<string>("sample_folder"),
  setMarks: (generation: number, items: Mark[]) => invoke<void>("set_marks", { generation, items }),
  getFields: (id: number) => invoke<Fields>("get_fields", { id }),
  setFields: (
    generation: number,
    items: FieldItem[],
    o: { expand: boolean; appendKeywords: boolean; onlyEmpty: boolean },
  ) => invoke<FieldItem[]>("set_fields", { generation, items, ...o }),
  previewText: (id: number, value: string) => invoke<string>("preview_text", { id, value }),
  countCodes: (value: string) => invoke<number>("count_codes", { value }),
  histogram: (id: number) => invoke<Histogram>("frame_histogram", { id }),
  lookAhead: (fits: number[], fulls: number[], edge: number) =>
    invoke<void>("look_ahead", { fits, fulls, edge }),
  faces: (id: number) => invoke<Face[]>("frame_faces", { id }),
  scanFaces: (generation: number, on: (p: { done: number; total: number }) => void) =>
    invoke<void>("scan_faces", { generation, onProgress: channel(on) }),
  stopScan: () => invoke<void>("stop_scan"),
  shortlist: (generation: number, want: number) => invoke<Proposal>("shortlist", { generation, want }),
  setClocks: (generation: number, clocks: Record<string, number>, write: boolean) =>
    invoke<Frame[]>("set_clocks", { generation, clocks, write }),
  reveal: (id: number) => invoke<void>("reveal", { id }),
  framePath: (id: number) => invoke<string>("frame_path", { id }),

  volumes: () => invoke<Volume[]>("volumes"),
  ingestPreview: (options: IngestOptions, fresh: boolean) =>
    invoke<IngestPreview>("ingest_preview", { options, fresh }),
  ingestRun: (options: IngestOptions, on: (p: IngestProgress) => void) =>
    invoke<IngestReport>("ingest_run", { options, onProgress: channel(on) }),
  exportRun: (options: ExportOptions, on: (p: Step) => void) =>
    invoke<ExportReport>("export_run", { options, onProgress: channel(on) }),
  undoMove: () => invoke<{ restored: number; problems: string[] }>("undo_move"),
};

const PIXELS = navigator.userAgent.includes("Windows") ? "http://kl.localhost" : "kl://localhost";
export const pixelUrl = {
  thumb: (gen: number, id: number) => `${PIXELS}/thumb/${gen}/${id}`,
  fit: (gen: number, id: number, edge: number) => `${PIXELS}/fit/${gen}/${id}/${edge}`,
  face: (gen: number, id: number, n: number) => `${PIXELS}/face/${gen}/${id}/${n}`,
  tile: (gen: number, id: number, x: number, y: number) => `${PIXELS}/tile/${gen}/${id}/${x}/${y}`,
};

/** Rust errors arrive as plain sentences. */
export const message = (e: unknown) =>
  typeof e === "string" ? e : e instanceof Error ? e.message : "Something went wrong. Try again.";
