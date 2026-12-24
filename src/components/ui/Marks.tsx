// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

import type { Frame } from "../../lib/ipc";
import { labelColour } from "../../lib/order";
import { setStars } from "../../lib/store";
import { wax } from "../../lib/wax";
import { Star } from "./Icon";

export const pickName = (p: number) => (p === 1 ? "picked" : p === -1 ? "rejected" : "unmarked");
export function frameName(f: Frame) {
  return [f.name, pickName(f.pick), f.rating ? `${f.rating} stars` : "", f.label ? `${f.label} label` : ""]
    .filter(Boolean)
    .join(", ");
}
/** Camera and agency names differ at the end, so the middle gives way when space runs out. */
export function Name({ children: n, tail = 9 }: { children: string; tail?: number }) {
  const cut = n.length > tail + 6 ? n.length - tail : n.length;
  return (
    <span className="midclip" title={n}>
      <span>{n.slice(0, cut)}</span>
      {cut < n.length && <b>{n.slice(cut)}</b>}
    </span>
  );
}
export const Wax = ({ f }: { f: Frame }) =>
  f.pick ? (
    <span className="wax" style={{ backgroundImage: wax(f.pick === 1 ? "ring" : "cross", f.id) }} />
  ) : null;

const KNOWN: Record<string, string> = {
  Red: "var(--label-red)",
  Yellow: "var(--label-yellow)",
  Green: "var(--label-green)",
  Blue: "var(--label-blue)",
  Purple: "var(--label-purple)",
};
export const labelCss = (l: string) => KNOWN[labelColour(l)] ?? "#9a9a9a";
export const Dot = ({ label }: { label: string }) =>
  label ? (
    <span
      className="dot"
      style={{ "--c": labelCss(label) } as React.CSSProperties}
      title={`${label} label`}
    />
  ) : null;
export const Rated = ({ n }: { n: number }) =>
  n ? (
    <span className="inline-flex" title={`${n} stars`}>
      {Array.from({ length: n }, (_, i) => (
        // biome-ignore lint/suspicious/noArrayIndexKey: identical, never reordered
        <Star key={i} size={10} />
      ))}
    </span>
  ) : null;

export function StarPicker({
  value,
  onChange,
  label = "Stars",
}: {
  value: number;
  onChange?: (n: number) => void;
  label?: string;
}) {
  const change = onChange ?? setStars;
  return (
    <fieldset className="stars m-0 border-0 p-0" aria-label={label}>
      {[1, 2, 3, 4, 5].map((n) => (
        <button
          key={n}
          type="button"
          tabIndex={-1}
          data-on={n <= value}
          aria-label={`${n} stars`}
          aria-pressed={n === value}
          onClick={() => change(n === value ? 0 : n)}
        >
          <Star />
        </button>
      ))}
    </fieldset>
  );
}
