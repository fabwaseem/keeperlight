// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

import { useState } from "react";
import { ipc } from "../../lib/ipc";
import { fail } from "../../lib/store";

export function PathPicker({
  id,
  value,
  onChange,
  title,
  empty,
}: {
  id: string;
  value: string;
  onChange: (p: string) => void;
  title: string;
  empty: string;
}) {
  const [asking, setAsking] = useState(false);
  const choose = () => {
    setAsking(true);
    ipc
      .pickFolder(title)
      .then((p) => p && onChange(p), fail)
      .finally(() => setAsking(false));
  };
  return (
    <div className="flex min-w-0 gap-2">
      <span className={`field clip !flex-1 leading-[26px] ${value ? "" : "dim"}`} title={value}>
        {value || empty}
      </span>
      <button
        id={id}
        type="button"
        className="btn line"
        disabled={asking}
        aria-busy={asking}
        onClick={choose}
      >
        Choose
      </button>
    </div>
  );
}
export const VARIABLES = [
  "{yyyy}",
  "{mm}",
  "{dd}",
  "{hh}",
  "{mi}",
  "{ss}",
  "{seq:4}",
  "{name}",
  "{num}",
  "{job}",
  "{camera}",
];
export function TemplateInput({
  id,
  value,
  onChange,
  slash,
}: {
  id: string;
  value: string;
  onChange: (v: string) => void;
  slash?: boolean;
}) {
  return (
    <div className="grid gap-1.5">
      <input
        id={id}
        className="field"
        spellCheck={false}
        value={value}
        onChange={(e) => onChange(e.target.value)}
      />
      <div className="flex flex-wrap gap-x-0.5">
        {[...VARIABLES, ...(slash ? ["/"] : [])].map((v) => (
          <button
            key={v}
            type="button"
            className="btn dim narrow !h-6 min-w-6 !px-1.5"
            title={`Add ${v}`}
            onClick={() => onChange(value + v)}
          >
            {v}
          </button>
        ))}
      </div>
    </div>
  );
}
