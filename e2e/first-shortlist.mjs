// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

// How soon a folder that was never opened shows its shortlist: node e2e/first-shortlist.mjs <folder> [picture.png]
import { resolve } from "node:path";
import { launch, sleep, startVite, stopVite } from "./app.mjs";

await startVite();
const t = performance.now();
const say = (what) => console.log(`${what}: ${((performance.now() - t) / 1000).toFixed(1)} s after start`);
const a = await launch("first", { args: [resolve(process.argv[2])] });
const { page } = a;
page.setDefaultTimeout(150000);
await page.waitForSelector('.pane[data-state="ready"]');
await page.keyboard.press("d");
await page.locator(".moment").first().waitFor();
say("moments of the day on screen");
await page.locator(".shot").first().waitFor();
say("first proposal");
console.log(await page.getByTestId("covered").innerText());
if (process.argv[3]) {
  await sleep(4000);
  await page.screenshot({ path: resolve(process.argv[3]) });
}
const text = () => page.getByTestId("covered").innerText();
for (let n = 0; !/covered/.test(await text()); n++) {
  if (n > 170) throw new Error(`Not finished: ${await text()}`);
  if (n % 10 === 0) say(await text());
  await sleep(1000);
}
say("every frame looked at, whole list ready");
if (a.errors.length) console.log(a.errors);
await a.close();
stopVite();
process.exit(0);
