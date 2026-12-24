// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

const count = new Intl.NumberFormat("en");
export const num = (n: number) => count.format(n);
export const plural = (n: number, one: string, many = `${one}s`) => `${num(n)} ${n === 1 ? one : many}`;

export function bytes(n: number) {
  if (n < 1e6) return `${Math.max(1, Math.round(n / 1e3))} KB`;
  if (n < 1e9) return `${(n / 1e6).toFixed(n < 1e7 ? 1 : 0)} MB`;
  return `${(n / 1e9).toFixed(1)} GB`;
}
export function shutter(s: number) {
  if (s >= 0.4) return `${Number(s.toFixed(1))} s`;
  return `1/${Math.round(1 / s)} s`;
}
/** Capture times are camera wall-clock values, so they are always read as UTC. */
const part = (o: Intl.DateTimeFormatOptions) => new Intl.DateTimeFormat("en-GB", { timeZone: "UTC", ...o });
const D = part({ day: "numeric", month: "short", year: "numeric" });
const T = part({ hour: "2-digit", minute: "2-digit", second: "2-digit" });
const HM = part({ hour: "2-digit", minute: "2-digit" });
const DHM = part({ day: "numeric", month: "short", hour: "2-digit", minute: "2-digit" });
export const day = (ms: number) => D.format(ms);
export const clock = (ms: number) => T.format(ms);
export const hourMinute = (ms: number) => HM.format(ms);
export const dayTime = (ms: number) => DHM.format(ms);
/** "1 h 3 min 12 s", without the parts that are zero. */
export function span(ms: number) {
  const s = Math.round(ms / 1000);
  const parts: [number, string][] = [
    [Math.floor(s / 86400), s >= 172800 ? "days" : "day"],
    [Math.floor(s / 3600) % 24, "h"],
    [Math.floor(s / 60) % 60, "min"],
    [s % 60, "s"],
  ];
  return (
    parts
      .filter(([n]) => n)
      .map(([n, u]) => `${n} ${u}`)
      .join(" ") || "0 s"
  );
}
/** For long stretches: "52 days", "1 h 3 min". */
export const roughly = (ms: number) =>
  span(ms >= 86_400_000 ? Math.round(ms / 86_400_000) * 86_400_000 : Math.round(ms / 60_000) * 60_000);
export const baseName = (p: string) =>
  p
    .replace(/[\\/]+$/, "")
    .split(/[\\/]/)
    .pop() || p;
