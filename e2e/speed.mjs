// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

// Key press to painted picture, in the real app: node e2e/speed.mjs <folder with thousands of frames>
import { resolve } from "node:path";
import { launch, sleep, startVite, stopVite } from "./app.mjs";

const stats = (l) => {
  const s = [...l].sort((a, b) => a - b);
  const at = (p) => s[Math.min(s.length - 1, Math.floor(s.length * p))].toFixed(0);
  return `median ${at(0.5)} ms, p95 ${at(0.95)} ms, worst ${at(1)} ms (${s.length} presses)`;
};
await startVite();
const t = performance.now();
const a = await launch("speed", { args: [resolve(process.argv[2])] });
const { page } = a;
await page.waitForSelector('.pane[data-state="ready"]', { timeout: 30000 });
console.log(`start to first picture: ${(performance.now() - t).toFixed(0)} ms`);
await page.waitForFunction(() => /\d/.test(document.querySelector("[data-testid=tally]")?.textContent ?? ""));
console.log(await page.getByTestId("tally").innerText());
await page.evaluate(() => {
  window.times = [];
  window.soft = [];
  const pane = () => document.querySelector(".pane");
  addEventListener(
    "keydown",
    () => {
      const from = performance.now();
      if (!pane()) return;
      const old = pane().dataset.frame;
      let seen = false;
      const look = () => {
        const p = pane();
        const now = performance.now() - from;
        const state = p && p.dataset.frame !== old ? p.dataset.state : "";
        if (!seen && (state === "soft" || state === "ready")) {
          seen = true;
          window.soft.push(now);
        }
        if (state === "ready") window.times.push(now);
        else if (now < 4000) requestAnimationFrame(look);
      };
      requestAnimationFrame(look);
    },
    true,
  );
});
const run = async (name, keys, gap) => {
  await page.evaluate(() => {
    window.times = [];
    window.soft = [];
  });
  for (const k of keys) {
    await page.keyboard.press(k);
    await sleep(gap);
  }
  await sleep(500);
  console.log(`${name}: ${stats(await page.evaluate(() => window.times))}`);
  console.log(`   first usable picture: ${stats(await page.evaluate(() => window.soft))}`);
};
await run("while the folder is still being read", Array(20).fill("ArrowRight"), 150);
await run(
  "culling, 6 frames a second",
  Array(80)
    .fill(0)
    .map((_, i) => (i % 3 ? "x" : "p")),
  150,
);
await run("culling, 12 frames a second", Array(80).fill("ArrowRight"), 80);
await run(
  "jumps to frames never seen",
  ["End", "Home", "End", "Home"].concat(Array(12).fill("ArrowDown")),
  700,
);
const fps = await page.evaluate(async () => {
  document.dispatchEvent(new KeyboardEvent("keydown", { key: "g", bubbles: true }));
  await new Promise((r) => setTimeout(r, 1200));
  const el = document.querySelector("[aria-label='Contact sheet']");
  const gaps = [];
  let last = performance.now();
  for (let i = 0; i < 180; i++) {
    el.scrollTop += 60;
    await new Promise(requestAnimationFrame);
    const n = performance.now();
    gaps.push(n - last);
    last = n;
  }
  gaps.sort((x, y) => x - y);
  return `contact sheet scroll: median frame ${gaps[90].toFixed(1)} ms, p95 ${gaps[171].toFixed(1)} ms`;
});
console.log(fps);
// The shortlist, before and while faces are looked for.
await page.keyboard.press("e");
let t0 = performance.now();
await page.keyboard.press("d");
await page.locator(".shot").first().waitFor({ timeout: 120000 });
console.log(`shortlist on screen: ${(performance.now() - t0).toFixed(0)} ms`);
await page.locator(".film .cell").first().waitFor();
const swaps = [];
for (let i = 0; i < 12; i++) {
  const old = await page.locator('.shot[aria-current="true"]').getAttribute("data-frame");
  t0 = performance.now();
  await page.keyboard.press("x");
  await page.waitForFunction((o) => {
    const c = document.querySelector('.shot[aria-current="true"]');
    return c && c.dataset.frame !== o;
  }, old);
  swaps.push(performance.now() - t0);
}
console.log(`reject to the next best: ${stats(swaps)}`);
const faces = async () =>
  Number(
    (
      await page
        .getByTestId("scan")
        .innerText()
        .catch(() => "0, 0")
    )
      .match(/, ([\d,]+)/)?.[1]
      .replace(",", "") ?? 0,
  );
const [n0, s0] = [await faces(), performance.now()];
await sleep(30000);
console.log(
  `faces checked: ${((((await faces()) - n0) / (performance.now() - s0)) * 1000).toFixed(1)} frames a second`,
);
console.log(await page.evaluate(() => window.__TAURI_INTERNALS__.invoke("cache_stats")));
if (a.errors.length) console.log(a.errors);
await a.close();
stopVite();
process.exit(0);
