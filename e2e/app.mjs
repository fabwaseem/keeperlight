// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

// Starts the real app on its own data folder and connects Playwright to its WebView.
import { spawn } from "node:child_process";
import { mkdirSync, rmSync } from "node:fs";
import { resolve } from "node:path";
import { chromium } from "@playwright/test";

export const ROOT = resolve(import.meta.dirname, "..");
export const FIX = resolve(ROOT, ".fixtures/e2e");
export const EXE =
  process.env.KL_EXE ??
  resolve(process.env.CARGO_TARGET_DIR ?? resolve(ROOT, "target"), "debug/keeperlight.exe");
export const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
export const up = (url) =>
  fetch(url, { signal: AbortSignal.timeout(800) }).then(
    () => true,
    () => false,
  );

/** Everything below FIX is made by these scripts and removed again. KL_KEEP=1 leaves it for a look. */
function sweep() {
  if (process.env.KL_KEEP) return;
  try {
    rmSync(FIX, { recursive: true, force: true, maxRetries: 10, retryDelay: 200 });
  } catch (e) {
    console.log(`Could not remove ${FIX}: ${e.message}`);
  }
}
const mine = new Set();
// "exit" also follows a crash of the script, so a failed run cleans up too.
process.on("exit", () => {
  for (const c of mine) c.kill();
  vite?.kill();
  sweep();
});
for (const s of ["SIGINT", "SIGTERM", "SIGBREAK"]) process.on(s, () => process.exit(130));

let vite;
export async function startVite() {
  if (process.env.KL_EXE || (await up("http://localhost:1436"))) return;
  vite = spawn(process.execPath, [resolve(ROOT, "node_modules/vite/bin/vite.js")], {
    cwd: ROOT,
    stdio: "ignore",
  });
  for (let i = 0; i < 40 && !(await up("http://localhost:1436")); i++) await sleep(250);
}
export const stopVite = () => vite?.kill();

export async function launch(name, { args = [], fresh = true } = {}) {
  if (await up("http://127.0.0.1:9336/json/version"))
    throw new Error("Something already uses port 9336. Close the running Keeperlight first.");
  const data = resolve(FIX, `data-${name}`);
  if (fresh) rmSync(data, { recursive: true, force: true });
  mkdirSync(data, { recursive: true });
  const started = performance.now();
  const child = spawn(EXE, args, {
    env: {
      ...process.env,
      KEEPERLIGHT_DATA_DIR: data,
      WEBVIEW2_USER_DATA_FOLDER: resolve(ROOT, ".webview2/e2e"),
      WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: "--remote-debugging-port=9336",
    },
    stdio: "ignore",
  });
  mine.add(child);
  const ended = new Promise((r) => child.once("exit", r));
  ended.then(() => mine.delete(child));
  let browser;
  for (let i = 0; i < 100 && !browser; i++) {
    await sleep(100);
    browser = await chromium.connectOverCDP("http://127.0.0.1:9336", { timeout: 3000 }).catch(() => null);
  }
  if (!browser) throw new Error("The app did not open its WebView.");
  let page;
  for (let i = 0; i < 50 && !page; i++) {
    page = browser.contexts()[0].pages()[0];
    if (!page) await sleep(100);
  }
  page.setDefaultTimeout(process.env.KL_SLOW ? 60000 : 8000);
  const errors = [];
  page.on("console", (m) => m.type() === "error" && errors.push(`${m.text()} ${m.location().url}`));
  page.on("pageerror", (e) => errors.push(String(e)));
  await page.waitForSelector(".titlebar");
  // Chromium drops keys until a page was painted once. Nobody types into a window that shows nothing yet.
  await page.evaluate(
    () => new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(() => r()))),
  );
  // For failures only: what reached the window, without saying which letters.
  await page.evaluate(() => {
    window.trace = [];
    for (const k of ["keydown", "pointerdown", "blur", "focus"])
      window.addEventListener(
        k,
        (e) => {
          const known = e.key === "Escape" || (e.ctrlKey && e.key === "k");
          window.trace.push(`${Math.round(performance.now())} ${k} ${known ? e.key : ""}`);
          window.trace.splice(0, window.trace.length - 25);
        },
        true,
      );
  });
  return {
    page,
    data,
    errors,
    child,
    ready: performance.now() - started,
    /** Answers the next native folder or file dialog, which a WebView driver cannot click. */
    answer: (command, value) =>
      page.evaluate(
        ([command, value]) => {
          window.answers ??= {};
          window.answers[command] = value;
          if (window.realFetch) return;
          window.realFetch = window.fetch;
          window.fetch = (url, o) => {
            const name = String(url).split("/").pop();
            if (!(name in window.answers)) return window.realFetch(url, o);
            const headers = { "Tauri-Response": "ok", "Content-Type": "application/json" };
            return Promise.resolve(new Response(JSON.stringify(window.answers[name]), { headers }));
          };
        },
        [command, value],
      ),
    close: async () => {
      await page
        .locator(".win.close")
        .click({ timeout: 2000 })
        .catch(() => {});
      const done = await Promise.race([ended.then(() => true), sleep(10000).then(() => false)]);
      if (!done) child.kill();
      await browser.close().catch(() => {});
      for (let i = 0; i < 200 && (await up("http://127.0.0.1:9336/json/version")); i++) await sleep(100);
      return done;
    },
  };
}

/** A fresh connection, for when the page behind the old one is gone. */
export async function reconnect() {
  for (let i = 0; i < 4; i++) {
    const b = await chromium.connectOverCDP("http://127.0.0.1:9336", { timeout: 4000 }).catch(() => null);
    const page = b?.contexts()[0]?.pages()[0];
    if (page) return page;
    await sleep(500);
  }
  throw new Error("The page did not come back.");
}
