// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

// One hand-drawn set: 16 px grid, 1.5 px strokes.
const PATHS = {
  close: "M4 4l8 8M12 4l-8 8",
  min: "M3.5 8.5h9",
  max: "M4 4h8v8H4z",
  restore: "M3.5 6h6.5v6.5H3.5zM6 6V3.5h6.5V10H10",
  search: "M7 2.8a4.2 4.2 0 1 0 0 8.4 4.2 4.2 0 0 0 0-8.4zM10.2 10.2L13.5 13.5",
  settings: "M2.5 4.5h6M12 4.5h1.5M2.5 11.5H4M7.5 11.5h6M10.2 2.8v3.4M5.8 9.8v3.4",
  down: "M4.5 6.5L8 10l3.5-3.5",
  left: "M9.5 4.5L6 8l3.5 3.5",
  right: "M6.5 4.5L10 8l-3.5 3.5",
  clock: "M8 2.5a5.5 5.5 0 1 0 0 11 5.5 5.5 0 0 0 0-11zM8 5v3.2l2.2 1.3",
  folder: "M2.5 12.5v-9h4l1.5 2h5.5v7z",
  card: "M4 2.5h6l2.5 2.5v8.5H4zM6.5 5v2M9 5v2",
  out: "M8 10V2.8M5 5.5l3-3 3 3M3 9v4.2h10V9",
  info: "M2.5 3h11v10h-11zM9.5 3v10",
  filter: "M2.5 3.5h11L9.5 8.5v4l-3-1.5V8.5z",
  stack: "M2.5 6.5h8v7h-8zM5 6V4h8v7h-2M7.5 3.5v-1h6v6",
  grid: "M2.8 2.8h4v4h-4zM9.2 2.8h4v4h-4zM2.8 9.2h4v4h-4zM9.2 9.2h4v4h-4z",
  loupe: "M2.5 3.5h11v9h-11z",
  compare: "M2.5 3.5h11v9h-11zM8 3.5v9",
  link: "M6.8 9.2l2.4-2.4M7 4.8l1.3-1.3a2.8 2.8 0 0 1 4 4L11 8.8M9 11.2l-1.3 1.3a2.8 2.8 0 0 1-4-4L5 7.2",
  peak: "M2 12.5l4-7 2.5 4L10.5 6l3.5 6.5z",
  clip: "M2.5 13V9M5.5 13V6.5M8.5 13V8M11.5 13V3M13.5 3h-4",
  warn: "M8 2.5l6 10.8H2zM8 6.5v3.2M8 11.4v.4",
  check: "M3.5 8.5l3 3 6-7",
  ring: "M8 3.2c3.6-.3 5.6 1.6 5.5 4.8-.1 3.3-2.3 5-5.6 4.8C4.500 12.700 2.500 11 2.500 8c0-3.200 2.300-5 6.900-4.600",
  cross: "M3.500 3.800c3 2.300 6 5.400 9.200 8.600M12.500 3.500C9.500 6.200 6.500 9.200 3.300 12.300",
  none: "M3 8h10",
  sharp: "M8 2.500v2.500M8 11v2.500M2.500 8H5M11 8h2.500M8 7.200v1.600M7.200 8h1.600",
  plus: "M8 3.500v9M3.500 8h9",
  trash: "M3 4.500h10M6 4.500v-2h4v2M4.500 4.500l.7 9h5.600l.7-9",
  undo: "M5.500 3L2.500 6l3 3M2.800 6H10a3.500 3.500 0 0 1 0 7H6.500",
} as const;
export type IconName = keyof typeof PATHS;

export function Icon({ name, size = 16 }: { name: IconName; size?: number }) {
  return (
    <svg
      width={size}
      height={size}
      viewBox="0 0 16 16"
      fill="none"
      stroke="currentColor"
      strokeWidth="1.5"
      strokeLinecap="round"
      strokeLinejoin="round"
      aria-hidden="true"
    >
      <path d={PATHS[name]} />
    </svg>
  );
}
export const Star = ({ size = 12 }: { size?: number }) => (
  <svg width={size} height={size} viewBox="0 0 12 12" fill="currentColor" aria-hidden="true">
    <path d="M6 .8l1.600 3.400 3.700.450-2.700 2.550.7 3.700L6 9.100l-3.300 1.800.7-3.700L.7 4.650l3.700-.450z" />
  </svg>
);
