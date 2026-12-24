// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

// Saves empty, error, busy and menu states, and window sizes: node e2e/states.mjs [dark|light]
import {
  cpSync,
  existsSync,
  linkSync,
  mkdirSync,
  readdirSync,
  readFileSync,
  rmSync,
  writeFileSync,
} from "node:fs";
import { join } from "node:path";
import { FIX, launch, ROOT, sleep, startVite, stopVite } from "./app.mjs";

const out = join(ROOT, "docs/screenshots");
const samples = join(ROOT, "src-tauri/samples");
const make = (name, from) => {
  const d = join(FIX, name);
  rmSync(d, { recursive: true, force: true });
  mkdirSync(d, { recursive: true });
  if (from) cpSync(from, d, { recursive: true });
  return d;
};
// Real camera names are short; clients and agencies make long ones.
const long = make("Harbour Cup final, Saturday evening session with sponsors and prize giving");
readdirSync(samples)
  .filter((f) => f.endsWith(".jpg"))
  .forEach((f, i) => {
    cpSync(
      join(samples, f),
      join(long, `2026-10-17_Harbour-Cup-final_evening-session_camera-B_Mira-Holm_${1000 + i}.jpg`),
    );
  });
writeFileSync(join(long, "0_DAMAGED_CARD_FILE.NEF"), Buffer.alloc(90000, 3));
const empty = make("Empty card");
const gone = make("Unplugged drive");
rmSync(gone, { recursive: true });
const card = make("STATECARD");
mkdirSync(join(card, "DCIM/100KL"), { recursive: true });
const big = Buffer.concat([readFileSync(join(samples, "SAMPLE_4101.jpg")), Buffer.alloc(20 << 20)]);
for (let i = 0; i < 24; i++) {
  big.writeUInt32LE(i, big.length - 4);
  writeFileSync(join(card, "DCIM/100KL", `KL_${2000 + i}.jpg`), big);
}
const many = make("Season archive");
const raws = join(ROOT, ".fixtures/raw-pixls/files");
if (existsSync(raws))
  for (let k = 0; k < 8; k++)
    for (const f of readdirSync(raws).filter((x) => !x.startsWith("Adobe")))
      linkSync(join(raws, f), join(many, `${String(k).padStart(3, "0")}_${f}`));

await startVite();
for (const theme of process.argv[2] ? [process.argv[2]] : ["dark", "light"]) {
  const name = `states-${theme}`;
  const a = await launch(name);
  const { page } = a;
  const cdp = () => page.context().newCDPSession(page);
  const shot = async (n) => {
    await sleep(300);
    await page.screenshot({ path: join(out, `${n}-${theme}.png`) });
  };
  const quiet = async () => {
    await page.mouse.move(640, 420);
    await page.mouse.move(700, 480);
    await sleep(250);
  };
  const open = async (d) => {
    await a.answer("pick_folder", d);
    await page.keyboard.press("Control+o");
  };
  await page.getByRole("button", { name: "Open the sample shoot" }).waitFor();
  await page.keyboard.press("Control+,");
  await page.getByRole("combobox", { name: "Appearance" }).click();
  await page.getByRole("option", { name: theme === "dark" ? "Dark room" : "Light table" }).click();
  await page.keyboard.press("Escape");
  await sleep(300);
  await open(empty);
  await page.getByRole("heading", { name: "No photos in this folder" }).waitFor();
  await shot("state-empty-folder");
  await open(gone);
  await page.getByRole("alert").waitFor();
  await shot("state-folder-missing");
  await open(long);
  await page.waitForSelector(".pane");
  await sleep(1800);
  await page.getByRole("combobox", { name: "Sort" }).click();
  await page.getByRole("option", { name: /name/i }).click();
  await page.keyboard.press("Home");
  await quiet();
  await shot("state-damaged-file");
  await page.keyboard.press("ArrowRight");
  await quiet();
  await shot("state-long-names");
  await page.locator(".cell").nth(3).click({ button: "right" });
  await shot("state-context-menu");
  await page.keyboard.press("Escape");
  await page.locator(".titlebar button").first().click();
  await shot("state-folder-menu");
  await page.keyboard.press("Escape");
  await sleep(200);
  await page.getByRole("button", { name: "Focus peaking" }).hover();
  await sleep(700);
  await shot("state-tooltip");
  await page.getByRole("searchbox", { name: "File name" }).fill("nothing like this");
  await shot("state-no-match");
  await page.getByRole("button", { name: "Clear filter" }).click();
  await page.keyboard.press("Control+a");
  await quiet();
  await shot("state-many-selected");
  await page.keyboard.press("Escape");

  const dest = make(`state-dest-${theme}`);
  await page.keyboard.press("Control+i");
  for (const [l, v] of [
    ["From", card],
    ["To", card],
  ]) {
    await a.answer("pick_folder", v);
    await page.getByLabel(l, { exact: true }).click();
  }
  await page.getByRole("dialog").getByRole("alert").waitFor();
  await shot("state-card-bad-destination");
  await a.answer("pick_folder", dest);
  await page.getByLabel("To", { exact: true }).click();
  await page.getByText("24 photos,").waitFor();
  await page.getByRole("button", { name: "Copy and verify" }).click();
  await page.getByRole("button", { name: "Stop after this file" }).waitFor();
  await sleep(200);
  await page.screenshot({ path: join(out, `state-card-copying-${theme}.png`) });
  await page.getByRole("heading", { name: "Copied and verified" }).waitFor({ timeout: 60000 });
  await shot("state-card-done");
  await page.keyboard.press("Escape");
  rmSync(dest, { recursive: true });

  // The four sizes the quality gate names.
  await open(readdirSync(many).length ? many : long);
  await page.waitForSelector('.pane[data-state="ready"]');
  await sleep(4000);
  const c = await cdp();
  for (const [n, width, height, k] of [
    ["1024x700", 1024, 700, 1],
    ["1440x900", 1440, 900, 1],
    ["2560x1440", 2560, 1440, 1],
    ["150-percent", 1280, 720, 1.5],
  ]) {
    await c.send("Emulation.setDeviceMetricsOverride", {
      width,
      height,
      deviceScaleFactor: k,
      mobile: false,
    });
    await sleep(500);
    await quiet();
    await shot(`size-${n}-single`);
    await page.keyboard.press("Alt+4");
    await page.keyboard.press("c");
    await page.keyboard.press("Alt+4");
    await sleep(900);
    await quiet();
    await shot(`size-${n}-compare`);
    await page.keyboard.press("g");
    await sleep(700);
    await quiet();
    await shot(`size-${n}-sheet`);
    await page.keyboard.press("d");
    await page.locator(".shot").first().waitFor({ timeout: 400000 });
    await sleep(900);
    await quiet();
    await shot(`size-${n}-shortlist`);
    const over = await page.evaluate(() => {
      const bad = [];
      for (const e of document.querySelectorAll(".bar *, .titlebar *, .side *, .tray *")) {
        const r = e.getBoundingClientRect();
        if (r.width && (r.right > innerWidth + 1 || r.bottom > innerHeight + 1) && !e.closest(".side"))
          bad.push(e.className || e.tagName);
      }
      return { bad: bad.slice(0, 6), wide: document.documentElement.scrollWidth > innerWidth };
    });
    if (over.bad.length || over.wide) console.log(n, theme, over);
    await page.keyboard.press("Control+i");
    await sleep(400);
    await shot(`size-${n}-dialog`);
    await page.keyboard.press("Escape");
    await page.keyboard.press("e");
    await sleep(300);
  }
  await c.send("Emulation.clearDeviceMetricsOverride");
  if (a.errors.length) console.log(a.errors);
  await a.close();
}
stopVite();
process.exit(0);
