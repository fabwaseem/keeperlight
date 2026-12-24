// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

import { type Fields, ipc } from "./ipc";

export interface Template {
  id: string;
  name: string;
  fields: Fields;
}
export const FIELD_NAMES: { key: string; label: string; rows?: number }[] = [
  { key: "caption", label: "Caption", rows: 3 },
  { key: "keywords", label: "Keywords, separated by commas", rows: 2 },
  { key: "headline", label: "Headline" },
  { key: "title", label: "Title" },
  { key: "creator", label: "Photographer" },
  { key: "copyright", label: "Copyright" },
  { key: "credit", label: "Credit" },
  { key: "source", label: "Source" },
  { key: "event", label: "Event" },
  { key: "location", label: "Location" },
  { key: "city", label: "City" },
  { key: "state", label: "State or province" },
  { key: "country", label: "Country" },
  { key: "job", label: "Job reference" },
  { key: "instructions", label: "Instructions" },
];
export const toText = (v: string | string[] | undefined) => (Array.isArray(v) ? v.join(", ") : (v ?? ""));
export const fromText = (key: string, t: string): string | string[] =>
  key === "keywords"
    ? t
        .split(/[,;\n]/)
        .map((k) => k.trim())
        .filter(Boolean)
    : t.trim();
export const isBlank = (v: string | string[] | undefined) => !v || v.length === 0;

export async function loadTemplates(): Promise<Template[]> {
  const t = await ipc.getNote("templates");
  try {
    const v = JSON.parse(t ?? "[]");
    return Array.isArray(v) ? v : [];
  } catch {
    return [];
  }
}
export const saveTemplates = (t: Template[]) => ipc.setNote("templates", JSON.stringify(t));
