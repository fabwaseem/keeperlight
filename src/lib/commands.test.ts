// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

import { expect, it, vi } from "vitest";

vi.mock("@tauri-apps/api/window", () => ({ getCurrentWindow: () => ({}) }));
vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn(), Channel: class {} }));
const { COMMANDS, keyName } = await import("./commands");

const ev = (key: string, code = "", m: Partial<KeyboardEvent> = {}) =>
  keyName({
    key,
    code,
    ctrlKey: false,
    shiftKey: false,
    altKey: false,
    metaKey: false,
    ...m,
  } as KeyboardEvent);

it("names keys the same on every layout", () => {
  expect(ev("p", "KeyP")).toBe("P");
  expect(ev(" ", "Space")).toBe("Space");
  expect(ev("&", "Digit1")).toBe("1"); // AZERTY without Shift
  expect(ev("3", "Numpad3")).toBe("3");
  expect(ev("?", "Slash", { shiftKey: true })).toBe("?");
  expect(ev("Z", "KeyZ", { ctrlKey: true, shiftKey: true })).toBe("Ctrl+Shift+Z");
});
it("never binds one key twice", () => {
  const keys = COMMANDS.flatMap((c) => c.keys);
  expect(new Set(keys).size).toBe(keys.length);
});
