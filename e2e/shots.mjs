// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

// Saves every main screen in both themes to docs/screenshots: node e2e/shots.mjs [dark|light]
import { cpSync, mkdirSync, rmSync } from "node:fs";
import { join } from "node:path";
import { FIX, launch, ROOT, sleep, startVite, stopVite } from "./app.mjs";

const out = join(ROOT, "docs/screenshots");
const shoot = join(FIX, "Harbour Cup final");
const card = join(FIX, "CARD");
for (const d of [shoot, card]) rmSync(d, { recursive: true, force: true });
cpSync(join(ROOT, "src-tauri/samples"), shoot, { recursive: true });
cpSync(join(ROOT, "src-tauri/samples"), join(card, "DCIM/101KL"), { recursive: true });
mkdirSync(join(FIX, "Photos 2026"), { recursive: true });
mkdirSync(out, { recursive: true });
await startVite();
const a = await launch("shots");
const { page } = a;
const settings = async (tab) => {
  await page.keyboard.press("Control+,");
  await page.getByRole("tab", { name: tab }).click();
  await sleep(350);
};
const quiet = async () => {
  await page.mouse.move(640, 420);
  await page.mouse.move(700, 480);
  await sleep(300);
};
let first = true;
for (const theme of process.argv[2] ? [process.argv[2]] : ["dark", "light"]) {
  const shot = async (n) => {
    await sleep(250);
    await page.screenshot({ path: join(out, `${n}-${theme}.png`) });
  };
  await settings("General");
  await page.getByRole("combobox", { name: "Appearance" }).click();
  await page.getByRole("option", { name: theme === "dark" ? "Dark room" : "Light table" }).click();
  await sleep(400);
  await shot("settings-general");
  await page.keyboard.press("Escape");
  await sleep(300);
  await shot("start");
  await a.answer("pick_folder", shoot);
  await page.keyboard.press("Control+o");
  await page.waitForSelector('.pane[data-state="ready"]');
  await sleep(2500);
  if (first) {
    for (const k of "xxpp5x3pp4x6p2xp3px".split("")) {
      await page.keyboard.press(k);
      await sleep(40);
    }
    await page.keyboard.press("Home");
    for (let i = 0; i < 3; i++) await page.keyboard.press("ArrowRight");
  }
  await sleep(400);
  await shot("culling-faded");
  await quiet();
  await shot("single");
  await page.keyboard.press("f");
  await shot("focus-peaking");
  await page.keyboard.press("f");
  await page.keyboard.press("End");
  await page.keyboard.press("j");
  await quiet();
  await shot("clipping");
  await page.keyboard.press("j");
  await page.keyboard.press("Home");
  await page.keyboard.press("ArrowDown");
  await page.keyboard.press("Alt+4");
  await sleep(700);
  await quiet();
  await shot("compare");
  await page.keyboard.press("Space");
  await sleep(900);
  await shot("compare-100");
  await page.keyboard.press("Space");
  await page.keyboard.press("g");
  await sleep(600);
  await quiet();
  await shot("contact-sheet");
  await page.keyboard.press("e");
  await page.keyboard.press("End");
  await sleep(500);
  await page.getByRole("option", { name: /SAMPLE_4128/ }).click();
  await sleep(1500);
  await quiet();
  await shot("side-panel-faces");
  await page.keyboard.press("v");
  await page.waitForSelector('[data-testid="faces"][data-waiting="0"]', { timeout: 30000 });
  await sleep(700);
  await quiet();
  await shot("faces");
  await page.keyboard.press("n");
  await sleep(900);
  await shot("face-100");
  await page.keyboard.press("Escape");
  await page.keyboard.press("g");
  await page.keyboard.press("m");
  await sleep(500);
  await quiet();
  await shot("moments-without-a-pick");
  await page.keyboard.press("m");
  await page.keyboard.press("d");
  await page.locator(".shot").first().waitFor();
  await page.waitForFunction(() => !document.querySelector("[data-testid=scan]"), null, { timeout: 60000 });
  await page.getByLabel("Keep about").fill("14");
  await page.keyboard.press("Enter");
  await sleep(900);
  await page.locator('.shot[aria-label*="4128"]').click();
  await quiet();
  await shot("shortlist");
  await page.keyboard.press("Control+k");
  await page.getByRole("dialog").getByRole("combobox").fill("clocks");
  await page.keyboard.press("Enter");
  await page.getByLabel("Camera to move").click();
  await page.getByRole("option", { name: "Canon EOS R5" }).click();
  for (const i of [0, 1]) {
    await page.getByRole("slider").nth(i).focus();
    await page.keyboard.press("End");
  }
  await sleep(400);
  await shot("match-clocks");
  await page.keyboard.press("Escape");
  await sleep(250);
  for (const t of ["Culling", "Templates", "Codes", "About"]) {
    await settings(t);
    if (first && t === "Templates") {
      await page.getByRole("button", { name: "New template" }).click();
      const d = page.getByRole("dialog");
      for (const [l, v] of [
        ["Name", "Harbour Cup"],
        ["Copyright", "2026 Mira Holm"],
        ["Photographer", "Mira Holm"],
        ["Event", "Harbour Cup final"],
        ["City", "Aarhus"],
      ]) {
        await d.getByLabel(l, { exact: true }).fill(v);
        await d.getByLabel(l, { exact: true }).blur();
      }
    }
    if (first && t === "Codes")
      await page
        .getByRole("textbox", { name: "Code replacements" })
        .fill("h10\tLena Ortiz (10)\tOrtiz\nh7\tSam Reed (7)\tReed\na4\tNora Lind (4)\tLind");
    await sleep(500);
    await shot(`settings-${t.toLowerCase()}`);
    await page.keyboard.press("Escape");
    await sleep(250);
  }
  await page.keyboard.press("Control+e");
  await a.answer("pick_folder", join(FIX, "Photos 2026"));
  await page.getByLabel("To", { exact: true }).click();
  await shot("export");
  await page.keyboard.press("Escape");
  await sleep(250);
  await page.keyboard.press("Control+i");
  await a.answer("pick_folder", card);
  await page.getByLabel("From", { exact: true }).click();
  await sleep(200);
  await a.answer("pick_folder", join(FIX, "Photos 2026"));
  await page.getByLabel("To", { exact: true }).click();
  await page.getByLabel("Job name").fill("Harbour Cup");
  await sleep(900);
  await shot("copy-from-card");
  await page.keyboard.press("Escape");
  await sleep(250);
  await page.keyboard.press("Control+k");
  await shot("palette");
  await page.keyboard.press("Escape");
  await sleep(250);
  await page.keyboard.press("F1");
  await shot("shortcuts");
  await page.keyboard.press("Escape");
  await sleep(250);
  await page.keyboard.press("e");
  await page.keyboard.press("Control+w");
  await sleep(400);
  first = false;
}
if (a.errors.length) console.log(a.errors);
await a.close();
stopVite();
process.exit(0);
