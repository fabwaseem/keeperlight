// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

// Runs a snippet against the running app: node e2e/look.mjs "<code using page, shot, sleep>"
import { chromium } from "@playwright/test";

const b = await chromium.connectOverCDP("http://127.0.0.1:9336");
const page = b.contexts()[0].pages()[0];
const errors = [];
page.on("console", (m) => m.type() === "error" && errors.push(m.text()));
page.on("pageerror", (e) => errors.push(String(e)));
const shot = (n) => page.screenshot({ path: `.fixtures/shots/${n}.png` });
const sleep = (n) => new Promise((r) => setTimeout(r, n));
try {
  const f = new (Object.getPrototypeOf(async () => {}).constructor)("page", "shot", "sleep", process.argv[2]);
  const r = await f(page, shot, sleep);
  if (r !== undefined) console.log(typeof r === "string" ? r : JSON.stringify(r, null, 1));
} catch (e) {
  console.log("FAILED", e.message.slice(0, 1500));
}
if (errors.length) console.log("ERRORS", errors.slice(0, 8));
process.exit(0);
