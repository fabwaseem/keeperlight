// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

// Drives every main workflow in the real app. Needs `cargo build -p keeperlight` first.
//   node e2e/run.mjs            all flows
//   node e2e/run.mjs cull       flows whose name contains "cull"
import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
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
import { FIX, launch, ROOT, reconnect, sleep, startVite, stopVite, up } from "./app.mjs";

const SAMPLES = join(ROOT, "src-tauri/samples");
const read = (...p) => readFileSync(join(...p), "utf8");
const md5 = (p) => createHash("md5").update(readFileSync(p)).digest("hex");
const files = (d) =>
  readdirSync(d, { recursive: true, withFileTypes: true })
    .filter((e) => e.isFile())
    .map((e) => join(e.parentPath, e.name));
function folder(name, from) {
  const d = join(FIX, name);
  rmSync(d, { recursive: true, force: true });
  mkdirSync(d, { recursive: true });
  if (from) cpSync(from, d, { recursive: true });
  return d;
}
async function until(what, f, ms = 10000) {
  const end = Date.now() + ms;
  for (;;) {
    const v = await f();
    if (v) return v;
    if (Date.now() > end) throw new Error(`Waited too long for: ${what}`);
    await sleep(60);
  }
}
const tally = (page) => page.getByTestId("tally").innerText();
const shown = (page) => page.locator(".pane").first().getAttribute("data-frame").then(Number);
const ready = (page, n = 1) =>
  until(
    `${n} panes with pixels`,
    async () => (await page.locator('.pane[data-state="ready"]').count()) === n,
  );
const analysed = (page) =>
  until("analysis", async () => (await page.locator('[role="progressbar"]').count()) === 0, 30000);
/** Mean colour of the centre of the stage as really painted. */
async function pixels(page, sel = ".pane") {
  const b = await page.locator(sel).first().boundingBox();
  const png = await page.screenshot({
    clip: { x: b.x + b.width / 4, y: b.y + b.height / 4, width: b.width / 2, height: b.height / 2 },
  });
  return createHash("md5").update(png).digest("hex");
}

const flows = {
  async "first run and sample"() {
    const a = await launch("first");
    const { page } = a;
    await page.getByRole("heading", { name: "Open a shoot and start picking" }).waitFor();
    await page.getByText("Open the sample shoot").click();
    await ready(page);
    assert.match(await tally(page), /^32 frames, 0 picked, 0 rejected/);
    assert.equal(
      files(join(a.data)).filter((f) => f.includes("SAMPLE_")).length > 0,
      true,
      "samples are copied, not opened in place",
    );
    assert.deepEqual(a.errors, []);
    assert.equal(await a.close(), true, "closes by itself");
  },

  async "cull, undo and sidecars"() {
    const shoot = folder("cull", SAMPLES);
    const before = Object.fromEntries(readdirSync(shoot).map((f) => [f, md5(join(shoot, f))]));
    writeFileSync(
      join(shoot, "SAMPLE_4103.xmp"),
      `<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"><rdf:Description rdf:about="" xmlns:xmp="http://ns.adobe.com/xap/1.0/" xmlns:crs="http://ns.adobe.com/camera-raw-settings/1.0/" xmp:Rating="4" crs:Exposure2012="+0.35"/></rdf:RDF></x:xmpmeta>`,
    );
    const a = await launch("cull", { args: [shoot] });
    const { page } = a;
    await ready(page);
    await analysed(page);
    const first = await shown(page);
    await page.keyboard.press("p");
    assert.notEqual(await shown(page), first, "auto-advance");
    await page.keyboard.press("x");
    await page.keyboard.press("2");
    await until("tally", async () => /1 picked, 1 rejected/.test(await tally(page)));
    assert.equal(await page.locator(".app.faded").count(), 1, "interface fades");
    await page.mouse.move(400, 300);
    await page.mouse.move(500, 380);
    assert.equal(await page.locator(".app.faded").count(), 0, "mouse brings it back");
    const one = await until(
      "sidecar",
      () => existsSync(join(shoot, "SAMPLE_4101.xmp")) && read(shoot, "SAMPLE_4101.xmp"),
    );
    assert.match(one, /pick="1"|<xmpDM:pick>1/);
    const two = await until(
      "reject sidecar",
      () => existsSync(join(shoot, "SAMPLE_4102.xmp")) && read(shoot, "SAMPLE_4102.xmp"),
    );
    assert.match(two, /Rating="-1"|Rating>-1</);
    const three = await until(
      "edited sidecar",
      () => /Rating="2"/.test(read(shoot, "SAMPLE_4103.xmp")) && read(shoot, "SAMPLE_4103.xmp"),
    );
    assert.match(three, /crs:Exposure2012="\+0\.35"/, "unknown fields stay");
    await page.keyboard.press("Control+z");
    await until("undo written", () => /Rating="4"/.test(read(shoot, "SAMPLE_4103.xmp")));
    await page.keyboard.press("Control+z");
    await until("undo", async () => /1 picked, 0 rejected/.test(await tally(page)));
    await page.keyboard.press("Control+Shift+z");
    await until("redo", async () => /1 picked, 1 rejected/.test(await tally(page)));
    await page.keyboard.press("Home");
    await page.keyboard.press("6");
    await until("label", () => /Red/.test(read(shoot, "SAMPLE_4101.xmp")));
    for (const [f, h] of Object.entries(before)) assert.equal(md5(join(shoot, f)), h, `${f} untouched`);
    assert.deepEqual(a.errors, []);
    await a.close();
    // Marks survive a restart even if the sidecar is all there is.
    const b = await launch("cull2", { args: [shoot] });
    await ready(b.page);
    await until("marks read from XMP", async () => /1 picked, 1 rejected/.test(await tally(b.page)));
    await b.close();
  },

  async "closing right after a mark"() {
    const shoot = folder("closing", SAMPLES);
    const a = await launch("closing", { args: [shoot] });
    await ready(a.page);
    for (const key of ["p", "x", "p", "3"]) await a.page.keyboard.press(key);
    const t = performance.now();
    assert.ok(await a.close(), "the app closes by itself");
    const ms = Math.round(performance.now() - t);
    assert.ok(ms < 4000, `closed in ${ms} ms`);
    for (const [n, want] of [
      ["4101", /pick="1"|<xmpDM:pick>1/],
      ["4102", /Rating="-1"|Rating>-1</],
      ["4103", /pick="1"|<xmpDM:pick>1/],
      ["4104", /Rating="3"|Rating>3</],
    ])
      assert.match(read(shoot, `SAMPLE_${n}.xmp`), want, n);
    console.log(`      closed in ${ms} ms with four marks just made`);
  },
  async "compare, zoom, peaking, clipping"() {
    const a = await launch("compare", { args: [folder("compare", SAMPLES)] });
    const { page } = a;
    await ready(page);
    await analysed(page);
    const fit = await pixels(page);
    await page.keyboard.press("f");
    await sleep(250);
    assert.notEqual(await pixels(page), fit, "peaking paints");
    await page.keyboard.press("f");
    await sleep(250);
    assert.equal(await pixels(page), fit, "peaking off restores the picture");
    await page.keyboard.press("Space");
    await until(
      "100%",
      async () =>
        (await page
          .locator(".zoomtag")
          .innerText()
          .catch(() => "")) === "100%",
    );
    assert.notEqual(await pixels(page), fit);
    await page.keyboard.press("Space");
    await page.keyboard.press("c");
    await ready(page, 2);
    await page.keyboard.press("Alt+4");
    await ready(page, 4);
    await page
      .locator(".pane")
      .nth(1)
      .click({ position: { x: 200, y: 120 } });
    await until("linked zoom", async () => (await page.locator(".zoomtag").count()) === 4);
    await page.keyboard.press("l");
    await page.keyboard.press("Space");
    await until("unlinked zoom", async () => (await page.locator(".zoomtag").count()) === 3);
    await page.keyboard.press("l");
    await page.keyboard.press("p");
    await until("pick in compare", async () => /1 picked/.test(await tally(page)));
    await page.keyboard.press("Escape");
    await page.keyboard.press("Escape");
    await page.keyboard.press("Escape");
    assert.equal((await page.locator(".pane").count()) < 4, true);
    assert.deepEqual(a.errors, []);
    await a.close();
  },

  async "linked pan reaches every pane"() {
    const a = await launch("linked", { args: [folder("linked", SAMPLES)] });
    const { page } = a;
    await ready(page);
    await analysed(page);
    await page.keyboard.press("c");
    await page.keyboard.press("Alt+4");
    await ready(page, 4);
    await page.keyboard.press("Space");
    await until("four at 100%", async () => {
      const t = await page.locator(".zoomtag").allInnerTexts();
      return t.length === 4 && t.every((x) => x === "100%");
    });
    await sleep(500);
    const all = async () => {
      const l = [];
      for (let i = 0; i < 4; i++) {
        const b = await page.locator(".pane").nth(i).boundingBox();
        const clip = { x: b.x + 8, y: b.y + 8, width: b.width - 16, height: b.height - 16 };
        l.push(
          createHash("md5")
            .update(await page.screenshot({ clip }))
            .digest("hex"),
        );
      }
      return l;
    };
    const drag = async () => {
      const b = await page.locator(".pane").nth(2).boundingBox();
      await page.mouse.move(b.x + b.width / 2, b.y + b.height / 2);
      await page.mouse.down();
      await page.mouse.move(b.x + b.width / 2 - 90, b.y + b.height / 2 - 50, { steps: 6 });
      await page.mouse.up();
      await sleep(600);
    };
    const changed = (x, y) => x.map((v, i) => v !== y[i]);
    const one = await all();
    await drag();
    const two = await all();
    assert.deepEqual(changed(one, two), [true, true, true, true], "a drag in one pane moves all four");
    await page.keyboard.press("l");
    await drag();
    assert.deepEqual(changed(two, await all()), [false, false, true, false], "unlinked, only that pane");
    assert.deepEqual(a.errors, []);
    await a.close();
  },

  async "burst shortcut, end of cull and resuming"() {
    const shoot = folder("burst", SAMPLES);
    const a = await launch("burst", { args: [shoot] });
    const { page } = a;
    await ready(page);
    await analysed(page);
    const keep = page.getByRole("button", { name: /Keep this, reject the rest/ });
    for (let i = 0; i < 32 && !(await keep.count()); i++) await page.keyboard.press("ArrowRight");
    const at = await shown(page);
    await page.keyboard.press("Shift+P");
    const n = await until("burst marked", async () => {
      const m = /1 picked, (\d+) rejected/.exec(await tally(page));
      return m && Number(m[1]);
    });
    assert.ok(n >= 1);
    assert.notEqual(await shown(page), at, "goes on to the next burst");
    await page.keyboard.press("Control+z");
    await until("one undo for the whole burst", async () => /0 picked, 0 rejected/.test(await tally(page)));
    await page.keyboard.press("Home");
    for (let i = 0; i < 32; i++) await page.keyboard.press(i % 3 ? "x" : "p");
    await page.getByText("That was the last one. 11 picked, 21 rejected.").waitFor();
    await page.keyboard.press("Home");
    for (let i = 0; i < 9; i++) await page.keyboard.press("ArrowRight");
    const left = await shown(page);
    await sleep(2200);
    await a.close();
    const b = await launch("burst", { args: [shoot], fresh: false });
    await b.page.getByText("Back where you left off.").waitFor();
    assert.equal(await shown(b.page), left);
    assert.deepEqual([...a.errors, ...b.errors], []);
    await b.close();
  },

  async "real sidecar keeps everything"() {
    const shoot = folder("xmp", SAMPLES);
    const file = join(shoot, "SAMPLE_4101.xmp");
    cpSync(join(ROOT, "e2e/lightroom.xmp"), file);
    const before = read(file);
    const a = await launch("xmp", { args: [shoot] });
    const { page } = a;
    await ready(page);
    await analysed(page);
    await page.keyboard.press("5");
    await until("rating", () => /xmp:Rating="5"/.test(read(file)));
    await page.keyboard.press("Home");
    const cap = page.getByRole("complementary").getByLabel("Caption", { exact: true });
    await cap.fill("New caption & <more>");
    await cap.blur();
    await until("caption", () => /New caption &amp; &lt;more&gt;/.test(read(file)));
    const after = read(file);
    for (const line of before.split(/\r?\n/).filter((l) => /crs:|xmpMM:|stEvt:|lr:|studio:/.test(l)))
      assert.ok(after.includes(line.trim().replace(/>$/, "")), `kept: ${line.trim()}`);
    assert.match(after, /xml:lang="de-DE">Hafen</, "other languages stay");
    assert.deepEqual(a.errors, []);
    await a.close();
  },

  async "damaged files and a stopped card copy"() {
    const shoot = folder("damaged", SAMPLES);
    writeFileSync(join(shoot, "A_EMPTY.NEF"), "");
    writeFileSync(join(shoot, "A_NOISE.CR3"), Buffer.alloc(200000, 7));
    writeFileSync(join(shoot, "A_CUT.jpg"), readFileSync(join(shoot, "SAMPLE_4102.jpg")).subarray(0, 900));
    writeFileSync(join(shoot, "SAMPLE_4105.xmp"), "<x:xmpmeta broken");
    const a = await launch("damaged", { args: [shoot] });
    const { page } = a;
    await until("tally", async () => /^35 frames/.test(await tally(page).catch(() => "")));
    await analysed(page);
    let bad = 0;
    await page.keyboard.press("Home");
    for (let i = 0; i < 35; i++) {
      await until("settled", async () =>
        ["ready", "error"].includes(await page.locator(".pane").first().getAttribute("data-state")),
      );
      if ((await page.locator('.pane[data-state="error"]').count()) === 1) {
        bad++;
        assert.ok((await page.locator(".pane [role=alert], .pane .stagemsg").innerText()).length > 20);
      }
      await page.keyboard.press("ArrowRight");
    }
    assert.equal(bad, 3, "each damaged file explains itself");
    assert.equal(
      read(shoot, "SAMPLE_4105.xmp"),
      "<x:xmpmeta broken",
      "a sidecar we cannot read is left alone",
    );

    // A card large enough to stop half way.
    const card = folder("bigcard");
    mkdirSync(join(card, "DCIM/100BIG"), { recursive: true });
    const big = Buffer.concat([readFileSync(join(SAMPLES, "SAMPLE_4101.jpg")), Buffer.alloc(24 << 20)]);
    for (let i = 0; i < 60; i++) {
      big.writeUInt32LE(i, big.length - 4);
      writeFileSync(join(card, "DCIM/100BIG", `BIG_${1000 + i}.jpg`), big);
    }
    const dest = folder("bigdest");
    await page.keyboard.press("Control+i");
    for (const [l, v] of [
      ["From", card],
      ["To", dest],
    ]) {
      await a.answer("pick_folder", v);
      await page.getByLabel(l, { exact: true }).click();
    }
    await page.getByText("60 photos,").waitFor();
    await page.getByRole("button", { name: "Copy and verify" }).click();
    await until("some copied", () => files(dest).filter((f) => f.endsWith(".jpg")).length >= 3);
    await page.getByRole("button", { name: "Stop after this file" }).click();
    await page.getByText("Do not format the card yet.").waitFor();
    const got = files(dest);
    assert.ok(got.length < 60 && got.every((f) => f.endsWith(".jpg")), "no half files left behind");
    const hashes = new Set(files(card).map(md5));
    assert.ok(
      got.every((f) => hashes.has(md5(f))),
      "what was copied is whole",
    );
    await page.keyboard.press("Escape");
    // Trying again continues with the rest.
    await page.keyboard.press("Control+i");
    await a.answer("pick_folder", card);
    await page.getByLabel("From", { exact: true }).click();
    await page.getByText(`${60 - got.length} photos,`).waitFor();
    // The three damaged files answer 404 or 422. Nothing else may go wrong.
    assert.deepEqual(
      a.errors.filter((e) => !/status of 4(04|22)/.test(e)),
      [],
    );
    await a.close();
    for (const d of [card, dest]) rmSync(d, { recursive: true });
  },

  async "camera files from raw.pixls.us"() {
    const src = join(ROOT, ".fixtures/raw-pixls/files");
    if (!existsSync(src)) return console.log("      skipped: no samples downloaded, see README");
    const shoot = folder("camera");
    const wanted = process.env.KL_CAMERAS ? new RegExp(process.env.KL_CAMERAS) : /./;
    const names = readdirSync(src).filter((n) => wanted.test(n));
    for (const n of names) linkSync(join(src, n), join(shoot, n));
    const sums = names.map((n) => md5(join(src, n)));
    const a = await launch("camera", { args: [shoot] });
    const { page } = a;
    await ready(page);
    await analysed(page);
    await page.getByRole("combobox", { name: "Sort" }).click();
    await page.getByRole("option", { name: /name/i }).click();
    await page.keyboard.press("Home");
    const out = join(FIX, "camera-shots");
    rmSync(out, { recursive: true, force: true });
    mkdirSync(out);
    const seen = new Set();
    for (let i = 0; i < names.length; i++) {
      const n = await until("the next file, sharp", async () => {
        const t = await page.locator(".tray .midclip").getAttribute("title");
        const f = names.find((x) => x === t && !seen.has(x));
        return (await page.locator('.pane[data-state="ready"]').count()) === 1 && f;
      });
      seen.add(n);
      await sleep(150);
      await page.screenshot({ path: join(out, `${n}.png`) });
      const t = performance.now();
      await page.keyboard.press("Space");
      await until(
        `100% of ${n}`,
        async () =>
          (await page
            .locator(".zoomtag")
            .innerText()
            .catch(() => "")) === "100%",
        30000,
      );
      const ms = performance.now() - t;
      await page.screenshot({ path: join(out, `${n}-100.png`) });
      const facts = (await page.locator(".facts").innerText()).replace(/\n+/g, " | ");
      console.log(`      ${n}: 100% in ${ms.toFixed(0)} ms. ${facts}`);
      await page.keyboard.press("Space");
      await page.keyboard.press("p");
    }
    await sleep(800);
    assert.deepEqual(
      names.map((n) => md5(join(src, n))),
      sums,
      "marking changed no RAW file",
    );
    assert.equal(readdirSync(shoot).filter((f) => f.endsWith(".xmp")).length, names.length);
    assert.deepEqual(a.errors, []);
    await a.close();
  },

  async "filter, bursts and contact sheet"() {
    const a = await launch("filter", { args: [folder("filter", SAMPLES)] });
    const { page } = a;
    await ready(page);
    await analysed(page);
    for (const k of ["p", "ArrowRight", "p", "5", "x"]) await page.keyboard.press(k);
    await page.mouse.move(300, 300);
    await page.mouse.move(420, 380);
    await page.getByRole("button", { name: "Only picked" }).click();
    await until("picked only", async () => /^2 of 32/.test(await tally(page)));
    await page.getByRole("button", { name: "Clear", exact: true }).click();
    await page.getByRole("searchbox", { name: "File name" }).fill("4110");
    await until("by name", async () => /^1 of 32/.test(await tally(page)));
    await page.getByRole("searchbox", { name: "File name" }).fill("zzz");
    await page.getByRole("heading", { name: "No frames match this filter" }).waitFor();
    await page.getByRole("button", { name: "Clear filter" }).click();
    await page.getByRole("combobox", { name: "Lens" }).click();
    await page
      .getByRole("listbox", { name: "Lens" })
      .or(page.locator(".pop"))
      .getByRole("option")
      .nth(1)
      .click();
    await until("by lens", async () => / of 32/.test(await tally(page)));
    await page.getByRole("button", { name: "Clear", exact: true }).click();
    await page.keyboard.press("g");
    await page.keyboard.press("s");
    const stacked = await until("stacks", async () => {
      const m = /^(\d+) of 32/.exec(await tally(page));
      return m && Number(m[1]);
    });
    assert.ok(stacked < 32 && stacked > 3);
    await page.keyboard.press("s");
    await page.keyboard.press("Control+a");
    await page.keyboard.press("3");
    await page.keyboard.press("Control+z");
    assert.deepEqual(a.errors, []);
    await a.close();
  },

  async "captions, templates and codes"() {
    const shoot = folder("caption", SAMPLES);
    const a = await launch("caption", { args: [shoot] });
    const { page } = a;
    await ready(page);
    await analysed(page);
    await page.keyboard.press("Control+,");
    await page.getByRole("tab", { name: "Codes" }).click();
    await page
      .getByRole("textbox", { name: "Code replacements" })
      .fill("h10\tLena Ortiz (10)\tOrtiz\nh7\tSam Reed (7)");
    await page.getByText("2 codes ready").waitFor();
    await page.getByRole("tab", { name: "Templates" }).click();
    await page.getByRole("button", { name: "New template" }).click();
    await page.getByLabel("Name", { exact: true }).fill("Match day");
    await page.getByRole("dialog").getByLabel("Copyright").fill("2026 Test Studio");
    await page.getByRole("dialog").getByLabel("Copyright").blur();
    await sleep(400);
    await page.keyboard.press("Escape");
    await page
      .getByRole("complementary")
      .getByLabel("Caption", { exact: true })
      .fill("\\h10\\ beats \\h7\\ in {yyyy}");
    await page.getByRole("complementary").getByLabel("Caption", { exact: true }).blur();
    const x = await until(
      "caption file",
      () => existsSync(join(shoot, "SAMPLE_4101.xmp")) && read(shoot, "SAMPLE_4101.xmp"),
    );
    assert.match(x, /Lena Ortiz \(10\) beats Sam Reed \(7\) in 20\d\d/);
    await page.keyboard.press("Control+a");
    const keywords = page.getByRole("complementary").getByLabel(/^Keywords/);
    await keywords.fill("harbour, final");
    await keywords.blur();
    await page.getByText("32 frames updated.").waitFor();
    await until(
      "keywords in every sidecar",
      () =>
        readdirSync(shoot).filter((f) => f.endsWith(".xmp") && read(shoot, f).includes("harbour")).length ===
        32,
    );
    assert.match(read(shoot, "SAMPLE_4101.xmp"), /Lena Ortiz/, "an empty batch field changes nothing");
    await page.getByRole("button", { name: "Template" }).click();
    await page.getByRole("menuitem", { name: "Match day" }).click();
    await page.getByText(/applied to 32 frames/).waitFor();
    await until(
      "batch written",
      () =>
        readdirSync(shoot).filter((f) => f.endsWith(".xmp") && read(shoot, f).includes("2026 Test Studio"))
          .length === 32,
    );
    await page.keyboard.press("Control+z");
    await until(
      "batch undone",
      () =>
        readdirSync(shoot).filter((f) => f.endsWith(".xmp") && read(shoot, f).includes("2026 Test Studio"))
          .length === 0,
    );
    assert.match(read(shoot, "SAMPLE_4101.xmp"), /Lena Ortiz/);
    assert.deepEqual(a.errors, []);
    await a.close();
  },

  async "faces of a group portrait"() {
    const shoot = folder("faces", SAMPLES);
    const a = await launch("faces", { args: [shoot] });
    const { page } = a;
    await ready(page);
    await analysed(page);
    const film = (n) => page.getByRole("option", { name: new RegExp(`SAMPLE_${n}`) });
    await page.keyboard.press("End");
    await until("last frame", async () => (await film(4130).count()) === 1);
    await film(4125).click();
    const list = page.getByTestId("facelist").getByRole("button");
    await until("five faces in the side panel", async () => (await list.count()) === 5);
    const t = performance.now();
    await page.keyboard.press("v");
    const view = page.getByTestId("faces");
    await view.waitFor();
    await until("all frames looked at", async () => (await view.getAttribute("data-waiting")) === "0", 30000);
    console.log(`      six frames looked through in ${Math.round(performance.now() - t)} ms`);
    assert.equal(await view.locator(".facehead").count(), 6);
    assert.equal(await view.locator(".face").count(), 30, "five people in six frames, one row each");
    assert.equal(await view.locator(".face:disabled").count(), 0, "every blink is still a face");
    await until("close-ups painted", () =>
      view.locator(".face img").evaluateAll((l) => l.every((i) => i.complete && i.naturalWidth > 150)),
    );
    const last = await view.locator(".face small").allInnerTexts();
    assert.ok(last.filter((x, i) => i % 6 === 5 && /Softer/.test(x)).length >= 4, "the missed focus shows");
    assert.equal(last.filter((x, i) => i % 6 !== 5 && /Softer/.test(x)).length, 0, "and only there");
    const blinks = (n) => last.filter((x, i) => i % 6 === n && /Eyes closed/.test(x)).length;
    assert.deepEqual(
      [blinks(0), blinks(1), blinks(3), blinks(4)],
      [1, 1, 0, 2],
      "who blinks is said, the good frame is clean",
    );
    const now = async () =>
      Number(await view.locator(".facehead[data-active=true]").getAttribute("data-frame"));
    const start = await now();
    for (let i = 0; i < 3; i++) await page.keyboard.press("ArrowRight");
    assert.equal(await now(), start + 3, "arrow keys go from frame to frame");
    await page.keyboard.press("x");
    assert.equal(await now(), start + 3, "a mark does not move on while comparing");
    await page.keyboard.press("Shift+P");
    await until("one kept", async () => /1 picked, 5 rejected/.test(await tally(page)));
    await page.keyboard.press("Control+z");
    await page.keyboard.press("Control+z");
    await until("undone", async () => /0 picked, 0 rejected/.test(await tally(page)));
    await film(4128).click();
    await view.locator(".face").nth(3).dblclick();
    await ready(page);
    await until(
      "one face at 100%",
      async () =>
        (await page
          .locator(".zoomtag")
          .innerText()
          .catch(() => "")) === "100%",
    );
    const one = await pixels(page);
    await page.keyboard.press("n");
    await sleep(500);
    assert.notEqual(await pixels(page), one, "N goes to the next face");
    // A frame without faces says so instead of showing nothing.
    await page.keyboard.press("Escape");
    await page.keyboard.press("Home");
    await page.keyboard.press("n");
    await page.getByText("No faces found in this frame.").waitFor();
    await page.keyboard.press("v");
    await page.getByRole("heading", { name: "No faces found here" }).waitFor({ timeout: 20000 });
    await page.keyboard.press("Escape");
    await ready(page);
    assert.deepEqual(a.errors, []);
    await a.close();
  },

  async "marking while frames are still being looked at"() {
    const shoot = folder("early");
    for (let i = 0; i < 12; i++)
      for (const f of readdirSync(SAMPLES)) cpSync(join(SAMPLES, f), join(shoot, `${i}_${f}`));
    const a = await launch("early", { args: [shoot] });
    const { page } = a;
    await ready(page);
    for (const k of ["p", "x", "p"]) await page.keyboard.press(k);
    await until("three marks", async () => /2 picked, 1 rejected/.test(await tally(page)));
    assert.equal(await page.locator('[role="progressbar"]').count(), 1, "still at work");
    // The shortlist can be read, but not taken over before all of it is known.
    await page.keyboard.press("d");
    await page.locator(".moment").first().waitFor();
    await page.keyboard.press("Control+Enter");
    await analysed(page);
    assert.match(await tally(page), /2 picked, 1 rejected/);
    await until("sidecars", () => files(shoot).filter((f) => f.endsWith(".xmp")).length === 3);
    assert.deepEqual(a.errors, []);
    await a.close();
  },

  async "marking inside a filter skips nothing"() {
    const a = await launch("noskip", { args: [folder("noskip", SAMPLES)] });
    const { page } = a;
    await ready(page);
    await analysed(page);
    await page.getByRole("button", { name: "Only unmarked" }).click();
    const seen = [];
    for (let i = 0; i < 4; i++) {
      seen.push(await shown(page));
      await page.keyboard.press("x");
      await until("one fewer", async () => (await tally(page)).startsWith(`${31 - i} of 32`));
    }
    assert.deepEqual(seen, [0, 1, 2, 3], "every frame gets its turn");
    assert.deepEqual(a.errors, []);
    await a.close();
  },

  async "two cameras, one clock"() {
    const shoot = folder("clocks", SAMPLES);
    const a = await launch("clocks", { args: [shoot] });
    const { page } = a;
    await ready(page);
    await analysed(page);
    const before = md5(join(shoot, "SAMPLE_4131.jpg"));
    const names = async () => {
      await page.keyboard.press("End");
      await sleep(400);
      return page
        .locator(".film .cell")
        .evaluateAll((l) =>
          l
            .toSorted((x, y) => Number.parseFloat(x.style.left) - Number.parseFloat(y.style.left))
            .map((c) => c.getAttribute("aria-label").slice(7, 11)),
        );
    };
    assert.deepEqual((await names()).slice(-2), ["4129", "4130"], "the second camera is an hour early");
    await page.getByRole("button", { name: "clocks" }).click();
    await page.getByRole("menuitem", { name: "Match camera clocks" }).click();
    const d = page.getByRole("dialog");
    await d.getByLabel("Camera to move").click();
    await page.getByRole("option", { name: "Canon EOS R5" }).click();
    const [left, right] = [d.getByRole("slider").nth(0), d.getByRole("slider").nth(1)];
    await left.focus();
    await page.keyboard.press("End");
    await right.focus();
    await page.keyboard.press("End");
    await d.getByText("SAMPLE_4130.jpg").waitFor();
    await d.getByText("SAMPLE_4132.jpg").waitFor();
    assert.match(await d.getByTestId("offset").innerText(), /Canon EOS R5 clock is 59 min 56 s behind/);
    await d.getByRole("button", { name: /^Match \d+ photos/ }).click();
    await page.getByText(/photos from the Canon EOS R5 moved in time/).waitFor();
    assert.ok((await names()).slice(-8).includes("4132"), "now it sits with the others");
    const x = await until(
      "corrected time in the sidecar",
      () => existsSync(join(shoot, "SAMPLE_4132.xmp")) && read(shoot, "SAMPLE_4132.xmp"),
    );
    assert.match(x, /exif:DateTimeOriginal="2026-06-20T11:52:11/);
    assert.equal(existsSync(join(shoot, "SAMPLE_4130.xmp")), false, "the first camera is left alone");
    assert.equal(md5(join(shoot, "SAMPLE_4131.jpg")), before, "photos are never changed");
    await a.close();
    const b = await launch("clocks", { args: [shoot], fresh: false });
    await ready(b.page);
    await analysed(b.page);
    await b.page.keyboard.press("End");
    await until("clock remembered", async () =>
      (
        await b.page
          .locator(".film .cell")
          .evaluateAll((l) => l.slice(-10).map((c) => c.getAttribute("aria-label")))
      ).some((n) => n.includes("4132")),
    );
    await b.page.keyboard.press("Control+k");
    await b.page.getByRole("dialog").getByRole("combobox").fill("clocks");
    await b.page.keyboard.press("Enter");
    const e = b.page.getByRole("dialog");
    await e.getByLabel("Camera to move").click();
    await b.page.getByRole("option", { name: "Canon EOS R5" }).click();
    await e.getByRole("button", { name: "Back to its own time" }).click();
    await until("own time back in the sidecar", () =>
      /DateTimeOriginal="2026-06-20T10:52:15/.test(read(shoot, "SAMPLE_4132.xmp")),
    );
    assert.deepEqual([...a.errors, ...b.errors], []);
    await b.close();
  },

  async "moments without a pick"() {
    const shoot = folder("missed", SAMPLES);
    const a = await launch("missed", { args: [shoot] });
    const { page } = a;
    await ready(page);
    await analysed(page);
    const left = async () => Number((await page.getByTestId("missed").innerText()).match(/\d+/)[0]);
    const all = await left();
    assert.ok(all >= 4, `${all} moments`);
    await page.keyboard.press("p");
    await until("one fewer", async () => (await left()) === all - 1);
    await page.keyboard.press("Control+e");
    await page.getByTestId("missed-hint").getByRole("button").click();
    await until("only missed ones", async () => /^\d+ of 32 frames/.test(await tally(page)));
    // One pick per moment empties the list, however many frames each one holds.
    for (let i = 0; i < all - 1; i++) {
      assert.equal(await left(), all - 1 - i);
      await page.keyboard.press("p");
      await until("a moment goes", async () => (await left()) === all - 2 - i);
    }
    await page.getByRole("heading", { name: "No moment was missed" }).waitFor();
    await page.getByRole("button", { name: "Show all frames" }).click();
    await until("everything back", async () => /^32 frames/.test(await tally(page)));
    await page.keyboard.press("Control+e");
    await page.getByRole("dialog").waitFor();
    assert.equal(await page.getByTestId("missed-hint").count(), 0, "nothing left to warn about");
    await page.keyboard.press("Escape");
    assert.deepEqual(a.errors, []);
    await a.close();
  },

  async "shortlist of a day"() {
    const shoot = folder("shortlist", SAMPLES);
    // 41 numbers after the last portrait: a card somebody forgot.
    cpSync(join(shoot, "SAMPLE_4132.jpg"), join(shoot, "SAMPLE_4174.jpg"));
    const a = await launch("shortlist", { args: [shoot] });
    const { page } = a;
    await ready(page);
    await analysed(page);
    await page.keyboard.press("d");
    const day = page.getByTestId("day");
    const on = () => day.locator(".shot").evaluateAll((l) => l.map((x) => x.getAttribute("aria-label")));
    const active = () => day.locator('.shot[aria-current="true"]').getAttribute("aria-label");
    await day.locator(".shot").first().waitFor();
    await until("all faces looked at", async () => (await page.getByTestId("scan").count()) === 0, 60000);
    // Long lists are only drawn where one looks.
    await page.keyboard.press("End");
    const portrait = await until("the frame with open eyes", async () =>
      (await on()).find((n) => /412[5-9]|4130/.test(n)),
    );
    assert.match(portrait, /^SAMPLE_4128 Eyes open 1 of 6, unmarked/, "the one frame where nobody blinks");
    await day.getByText(/41 file numbers are missing: SAMPLE_4133 to SAMPLE_4173/).waitFor();
    assert.equal(
      (await tally(page)).startsWith("33 frames, 0 picked, 0 rejected"),
      true,
      "nothing is marked",
    );
    assert.equal(files(shoot).filter((f) => f.endsWith(".xmp")).length, 0, "and nothing written");

    // Rejecting the proposal shows the next best of the same scene at once.
    await day.locator(".shot", { has: page.getByText("1 of 6") }).click();
    assert.match(await active(), /4128/);
    assert.equal((await page.locator(".film .cell").count()) >= 6, true, "the film shows the whole moment");
    await page.keyboard.press("x");
    await until("a replacement", async () => /412[5-79]|4130/.test(await active()));
    assert.doesNotMatch(await active(), /Eyes open/, "and never claims open eyes when somebody blinks");
    await page.keyboard.press("Control+z");
    await until("the good one again", async () => (await on()).some((n) => n.includes("4128")));

    // The number is a wish for the whole folder, and own picks always stay.
    await page.getByLabel("Keep about").fill("12");
    await page.keyboard.press("Enter");
    await sleep(120);
    assert.equal(
      await page.evaluate(() => document.activeElement?.tagName),
      "BODY",
      "Enter leaves the field, so the next key is a mark",
    );
    await until(
      "twelve",
      async () => (await page.getByRole("button", { name: "Pick these 12" }).count()) === 1,
    );
    await page.keyboard.press("Home");
    await page.keyboard.press("p");
    await until("one of them is mine", async () => (await on()).some((n) => /Your pick/.test(n)));
    await page.keyboard.press("Control+Enter");
    await until("all picked", async () => /12 picked, 0 rejected/.test(await tally(page)));
    await page.getByRole("button", { name: "All picked" }).waitFor();
    await until("sidecars", () => files(shoot).filter((f) => f.endsWith(".xmp")).length >= 12);
    await page.keyboard.press("Control+z");
    await until("one Undo for all", async () => /1 picked, 0 rejected/.test(await tally(page)));
    await page.keyboard.press("Escape");
    await ready(page);
    assert.deepEqual(a.errors, []);
    await a.close();

    // What was found is kept: no second look at the same files.
    const b = await launch("shortlist", { args: [shoot], fresh: false });
    await ready(b.page);
    await analysed(b.page);
    const t = Date.now();
    await b.page.keyboard.press("d");
    await b.page.locator(".shot").first().waitFor();
    assert.ok(Date.now() - t < 1500, `${Date.now() - t} ms`);
    await b.page.keyboard.press("End");
    await until("eyes known", async () =>
      (await b.page.locator(".shot").evaluateAll((l) => l.map((x) => x.getAttribute("aria-label")))).some(
        (n) => /4128.*Eyes open/.test(n),
      ),
    );
    assert.deepEqual(b.errors, []);
    await b.close();
  },

  async "copy from card"() {
    const card = folder("card");
    mkdirSync(join(card, "DCIM/100TEST"), { recursive: true });
    cpSync(SAMPLES, join(card, "DCIM/100TEST"), { recursive: true });
    const [one, two] = [folder("ingest-a"), folder("ingest-b")];
    const a = await launch("ingest");
    const { page } = a;
    await page.getByRole("button", { name: "Copy from card" }).click();
    const pick = async (label, value) => {
      await a.answer("pick_folder", value);
      await page.getByLabel(label, { exact: true }).click();
    };
    await pick("From", card);
    await pick("To", one);
    await pick("And also to", two);
    await page.getByLabel("Job name").fill("Harbour run");
    await page.getByText("32 photos,").waitFor();
    await page.getByRole("button", { name: "Copy and verify" }).click();
    await page.getByRole("heading", { name: "Copied and verified" }).waitFor({ timeout: 30000 });
    const [x, y] = [
      files(one).filter((f) => f.endsWith(".jpg")),
      files(two).filter((f) => f.endsWith(".jpg")),
    ];
    assert.equal(x.length, 32);
    assert.equal(y.length, 32);
    assert.match(x[0], /Harbour run/);
    assert.deepEqual(x.map(md5).sort(), files(card).map(md5).sort(), "copies are identical");
    await page.getByRole("button", { name: "Start culling" }).click();
    await ready(page);
    assert.match(await tally(page), /^32 frames/);
    await page.keyboard.press("Control+i");
    await pick("From", card);
    await page.getByText(/All 32 photos were copied before/).waitFor();
    assert.deepEqual(a.errors, []);
    await a.close();
  },

  async "export, copy, move and undo"() {
    const shoot = folder("export", SAMPLES);
    const [jpg, moved] = [folder("export-jpg"), folder("export-moved")];
    const a = await launch("export", { args: [shoot] });
    const { page } = a;
    await ready(page);
    await analysed(page);
    for (let i = 0; i < 3; i++) await page.keyboard.press("p");
    const go = async (mode, dest, button) => {
      await page.keyboard.press("Control+e");
      await page.getByRole("button", { name: mode, exact: true }).click();
      await a.answer("pick_folder", dest);
      await page.getByLabel("To", { exact: true }).click();
      await page.getByRole("button", { name: button }).click();
    };
    await go("JPEG", jpg, "Export 3 photos");
    await page.getByText("3 photos exported.").waitFor({ timeout: 20000 });
    assert.equal(readdirSync(jpg).filter((f) => f.endsWith(".jpg")).length, 3);
    await go("Move originals", moved, "Move 3 photos");
    await page.getByText("3 photos moved.").waitFor({ timeout: 20000 });
    assert.equal(readdirSync(shoot).filter((f) => f.endsWith(".jpg")).length, 29);
    assert.ok(
      readdirSync(moved).some((f) => f.endsWith(".xmp")),
      "sidecars travel along",
    );
    await page.getByRole("button", { name: "Undo" }).click();
    await page.getByText(/moved back/).waitFor();
    assert.equal(readdirSync(shoot).filter((f) => f.endsWith(".jpg")).length, 32);
    assert.deepEqual(a.errors, []);
    await a.close();
  },

  async "raw layouts"() {
    const shoot = folder("raw");
    execFileSync(
      "cargo",
      [
        "run",
        "-q",
        "--release",
        "-p",
        "keeperlight-core",
        "--example",
        "fixtures",
        "--",
        "bench",
        shoot,
        "32",
      ],
      { cwd: ROOT, stdio: "inherit" },
    );
    const names = files(shoot).map((f) => f.split(".").pop().toLowerCase());
    assert.ok(new Set(names).size >= 4, `kinds: ${[...new Set(names)]}`);
    const a = await launch("raw", { args: [shoot] });
    const { page } = a;
    const count = Number(/^(\d+)/.exec(await until("tally", () => tally(page).catch(() => "")))[1]);
    for (let i = 0; i < count; i++) {
      await ready(page);
      await page.keyboard.press("ArrowRight");
    }
    assert.deepEqual(a.errors, []);
    await a.close();
  },

  async "developing a file without a preview"() {
    const shoot = folder("dng");
    execFileSync("python", [join(ROOT, "e2e/dng.py"), join(shoot, "BAYER.dng")]);
    const a = await launch("dng", { args: [shoot] });
    await ready(a.page);
    assert.match(await tally(a.page), /^1 frame,/);
    assert.deepEqual(a.errors, []);
    await a.close();
  },

  async "closing while a RAW is developed"() {
    const shoot = folder("dngclose");
    execFileSync("python", [join(ROOT, "e2e/dng.py"), join(shoot, "BAYER.dng")]);
    const left = () =>
      execFileSync("powershell", [
        "-NoProfile",
        "-Command",
        "@(Get-CimInstance Win32_Process -Filter \"Name='keeperlight-raw.exe'\" | ? { $_.CommandLine -match 'dngclose' }).Count",
      ])
        .toString()
        .trim();
    for (let i = 0; i < Number(process.env.KL_TRIES ?? 6); i++) {
      const a = await launch("dngclose", { args: [shoot] });
      await ready(a.page);
      await sleep((i % 6) * 8);
      await a.close();
      await sleep(700);
      assert.equal(left(), "0", `no decoder stays behind, try ${i + 1}`);
    }
  },

  async "messages never cover photos"() {
    const shoot = folder("messages", SAMPLES);
    const a = await launch("messages", { args: [shoot] });
    const { page } = a;
    await ready(page);
    await analysed(page);
    const cdp = await page.context().newCDPSession(page);
    const note = page.locator(".note");
    const gone = (what) => until(what, async () => (await note.count()) === 0, 16000);
    /** What the message touches, asked of the layout itself. */
    const covers = () =>
      page.evaluate(() => {
        const box = (e) => e.getBoundingClientRect();
        const n = box(document.querySelector(".note"));
        const list = document.querySelectorAll(
          ".pane, .slip, .film, .grid-scroll, .side, .bar, .titlebar, .tray .btn, .tray .zoomtag, .tray [role=slider], .tray .midclip, .stagebox :is(h1, h2, p, button), .dialog > .body, .dialog > footer",
        );
        const bad = [...list]
          .filter((e) => !e.closest(".note"))
          // Thumbnails scrolled out of the sheet are not on screen; the sheet itself is in the list.
          .filter((e) => !e.matches("h1, h2, p, button") || !e.closest(".stagecol") || e.closest(".tray"))
          // Behind an open dialog everything is covered by the dialog itself.
          .filter((e) => !document.querySelector(".dialog") || e.closest(".dialog"))
          .filter((e) => {
            const r = box(e);
            return (
              r.width &&
              r.left < n.right - 1 &&
              r.right > n.left + 1 &&
              r.top < n.bottom - 1 &&
              r.bottom > n.top + 1
            );
          })
          .map((e) => e.className || e.tagName);
        const text = document.querySelector(".note .text");
        if (n.left < 0 || n.right > innerWidth || n.bottom > innerHeight) bad.push("outside the window");
        if (text.scrollHeight > text.clientHeight + 1) bad.push(`cut: ${text.textContent}`);
        return bad;
      });
    for (const [size, width, height, deviceScaleFactor] of [
      ["1024x700", 1024, 700, 1],
      ["150%", 960, 600, 1.5],
      ["1440x900", 1440, 900, 1],
    ]) {
      await cdp.send("Emulation.setDeviceMetricsOverride", {
        width,
        height,
        deviceScaleFactor,
        mobile: false,
      });
      for (const [view, key] of [
        ["Sheet", "g"],
        ["Single", "e"],
        ["Compare", "c"],
      ]) {
        // With an action and an undo: keep one of the burst.
        await page.keyboard.press("e");
        await page.keyboard.press("Home");
        await page.keyboard.press("Shift+p");
        await note.getByRole("button", { name: "Undo" }).waitFor();
        await page.keyboard.press(key);
        if (view === "Compare") await page.keyboard.press("Alt+4");
        await sleep(250);
        await page.screenshot({ path: join(FIX, `note-${width}-${view}-1.png`) });
        const clash = await page.evaluate(() => {
          const l = [...document.querySelectorAll(".titlebar button, .titlebar .tally")];
          const r = l.map((e) => e.getBoundingClientRect()).sort((x, y) => x.left - y.left);
          return r.some((b, i) => i && b.left < r[i - 1].right - 1);
        });
        assert.equal(clash, false, `title bar at ${size}`);
        assert.deepEqual(await covers(), [], `action, ${view} at ${size}`);
        assert.equal(await page.evaluate(() => document.activeElement.closest(".note")), null, "focus stays");
        await note.getByRole("button", { name: "Undo" }).click();
        assert.equal(
          await page.evaluate(() => document.activeElement.closest(".note")),
          null,
          "after a click",
        );
        // A long error, as if the disk had failed.
        await page.evaluate(() => {
          const real = window.fetch;
          window.fetch = (url, o) => {
            if (!String(url).endsWith("/set_marks")) return real(url, o);
            window.fetch = real;
            const text =
              "SAMPLE_4101.jpg: The photo is not reachable right now. The change is kept and will be written next time you open this folder.";
            const headers = { "Tauri-Response": "error", "Content-Type": "application/json" };
            return Promise.resolve(new Response(JSON.stringify(text), { headers }));
          };
        });
        await page.keyboard.press("7");
        await page.locator('.note[data-tone="error"]').waitFor();
        await sleep(150);
        await page.screenshot({ path: join(FIX, `note-${width}-${view}-2.png`) });
        assert.deepEqual(await covers(), [], `error, ${view} at ${size}`);
        await note.getByRole("button", { name: "Dismiss" }).click();
        await gone("dismissed");
      }
    }
    await cdp.send("Emulation.setDeviceMetricsOverride", {
      width: 1024,
      height: 700,
      deviceScaleFactor: 1,
      mobile: false,
    });

    // Culling goes on while a message shows, and the message closes by itself.
    await page.keyboard.press("e");
    await page.keyboard.press("Home");
    await page.keyboard.press("End");
    const before = await shown(page);
    await page.keyboard.press("Home");
    await page.keyboard.press("Shift+p");
    await note.waitFor();
    const at = await shown(page);
    await page.keyboard.press("ArrowRight");
    await until("the next frame", async () => (await shown(page)) !== at);
    assert.notEqual(before, at);
    // Held by the mouse for longer than its life, then gone.
    const text = await note.locator(".text").innerText();
    await note.hover();
    await sleep(9500);
    assert.equal(await note.locator(".text").innerText(), text, "hover holds it");
    await page.mouse.move(300, 300);
    // Held by the focus, reached with the keyboard only.
    await note.getByRole("button", { name: "Dismiss" }).focus();
    await sleep(9500);
    assert.equal(await note.count(), 1, "focus holds it");
    await page.evaluate(() => document.activeElement.blur());
    await gone("the messages close by themselves");

    // An error that comes later does not cost the Undo that was on offer.
    await page.keyboard.press("Home");
    writeFileSync(join(shoot, "SAMPLE_4102.xmp"), "broken");
    await page.keyboard.press("Shift+p");
    await page.locator('.note[data-tone="error"]').waitFor();
    assert.deepEqual(await covers(), [], "a real sidecar error");
    await note.getByRole("button", { name: "Dismiss" }).click();
    await note.getByRole("button", { name: "Undo" }).click();
    await gone("undo used");

    // From a dialog: in its title row.
    await page.keyboard.press("Control+,");
    await page.getByRole("button", { name: "Clear", exact: true }).click();
    await page.locator(".dialog .note").waitFor();
    await page.screenshot({ path: join(FIX, "note-dialog.png") });
    assert.deepEqual(await covers(), [], "in a dialog");
    await page.keyboard.press("Escape");

    // On the start screen there are no photos; it must still leave the buttons free.
    await cdp.send("Emulation.setDeviceMetricsOverride", {
      width: 960,
      height: 600,
      deviceScaleFactor: 1.5,
      mobile: false,
    });
    await page.keyboard.press("Control+w");
    await page.getByRole("heading", { name: "Open a shoot and start picking" }).waitFor();
    await page.keyboard.press("Control+k");
    await page.keyboard.type("Auto-advance");
    await page.keyboard.press("Enter");
    await page.locator(".in-float .note").waitFor();
    await page.screenshot({ path: join(FIX, "note-start.png") });
    assert.deepEqual(await covers(), [], "on the start screen");
    await a.close();
  },

  async "recovering from a crashed page"() {
    const shoot = folder("crash", SAMPLES);
    const a = await launch("crash", { args: [shoot] });
    await ready(a.page);
    await a.page.keyboard.press("p");
    await until("saved", () => existsSync(join(shoot, "SAMPLE_4101.xmp")));
    const cdp = await a.page.context().newCDPSession(a.page);
    cdp.send("Page.crash").catch(() => {});
    await sleep(2500);
    const page = await reconnect();
    await ready(page);
    assert.match(await tally(page), /^32 frames, 1 picked/);
    await page.locator(".win.close").click();
    await until("closed", () => a.child.exitCode !== null);
    await until("port free", async () => !(await up("http://127.0.0.1:9336/json/version")), 20000);
  },

  async "accessibility of every main screen"() {
    const axe = read(ROOT, "node_modules/axe-core/axe.min.js");
    const a = await launch("a11y");
    const { page } = a;
    const bad = [];
    const check = async (screen) => {
      await sleep(350);
      if (!(await page.evaluate(() => !!window.axe))) await page.evaluate(axe);
      const r = await page.evaluate(async () => {
        const o = { runOnly: ["wcag2a", "wcag2aa", "wcag21a", "wcag21aa", "wcag22aa"] };
        const { violations } = await window.axe.run(document, o);
        return violations.map(
          (v) =>
            `${v.id}: ${v.nodes
              .slice(0, 3)
              .map((n) => n.html.slice(0, 150))
              .join(" | ")}`,
        );
      });
      bad.push(...r.map((x) => `${screen}: ${x}`));
    };
    const key = (k) => page.keyboard.press(k);
    const sample = async () => {
      await key("Control+k");
      await page.getByRole("dialog").getByRole("combobox").fill("sample shoot");
      await key("Enter");
    };
    await page.locator(".start").waitFor();
    for (const theme of ["Dark room", "Light table"]) {
      await key("Control+,");
      await page.getByRole("tab", { name: "General" }).click();
      await page.getByRole("combobox", { name: "Appearance" }).click();
      await page.getByRole("option", { name: theme }).click();
      for (const t of ["General", "Culling", "Templates", "Codes", "About"]) {
        await page.getByRole("tab", { name: t }).click();
        await check(`${theme}, settings ${t}`);
      }
      await key("Escape");
      await sleep(250);
      await check(`${theme}, start`);
      await sample();
      await ready(page);
      await analysed(page);
      await check(`${theme}, single`);
      for (const [k, n] of [
        ["g", "sheet"],
        ["c", "compare"],
        ["v", "faces"],
        ["d", "shortlist"],
      ]) {
        await key(k);
        if (k === "d") await page.locator(".shot").first().waitFor();
        await check(`${theme}, ${n}`);
      }
      for (const [k, n] of [
        ["Control+e", "export"],
        ["Control+i", "copy from card"],
        ["Control+k", "palette"],
        ["F1", "shortcuts"],
      ]) {
        await key(k);
        await page.getByRole("dialog").waitFor();
        await check(`${theme}, ${n}`);
        // Focus stays inside an open dialog and comes back when it closes.
        for (let i = 0; i < 12; i++) await key("Tab");
        assert.ok(
          await page.evaluate(() => !!document.activeElement?.closest("[role=dialog]")),
          `${n} holds the focus`,
        );
        await key("Escape");
        await page.getByRole("dialog").waitFor({ state: "detached" });
      }
      await key("e");
      await key("Control+w");
      await page.locator(".start").waitFor();
    }
    for (const b of bad) console.log(`      ${b}`);
    assert.equal(bad.length, 0, "axe finds nothing");
    // Windows high contrast: the current frame is still marked.
    await page.emulateMedia({ forcedColors: "active", reducedMotion: "reduce" });
    await sample();
    await ready(page);
    await key("d");
    await page.locator('.shot[aria-current="true"]').waitFor();
    const o = await page
      .locator('.shot[aria-current="true"] .pic')
      .evaluate((e) => [getComputedStyle(e).outlineStyle, getComputedStyle(e).outlineWidth]);
    assert.deepEqual(o, ["solid", "2px"]);
    await page.emulateMedia({ forcedColors: null, reducedMotion: null });
    assert.deepEqual(a.errors, []);
    await a.close();
  },

  async "keyboard, palette, settings, errors"() {
    const empty = folder("empty");
    const a = await launch("keys", { args: [empty] });
    const { page } = a;
    await page.getByRole("heading", { name: "No photos in this folder" }).waitFor();
    await page.keyboard.press("Control+k");
    await page
      .getByRole("combobox", { name: "Search commands" })
      .or(page.getByLabel("Search commands"))
      .first()
      .fill("sample");
    await page.keyboard.press("Enter");
    await ready(page);
    await page.keyboard.press("F1");
    await page.getByRole("heading", { name: "Keyboard shortcuts" }).waitFor();
    await page.keyboard.press("Escape");
    await page.keyboard.press("Control+,");
    await page.getByRole("combobox", { name: "Appearance" }).click();
    await page.getByRole("option", { name: "Light table" }).click();
    await until("light", () => page.evaluate(() => document.documentElement.dataset.theme === "light"));
    await page.keyboard.press("Escape");
    await sleep(500);
    // A folder that has gone away explains itself on the start screen.
    const gone = folder("gone", SAMPLES);
    await a.answer("pick_folder", gone);
    rmSync(gone, { recursive: true });
    await page.keyboard.press("Control+o");
    await page.getByRole("alert").waitFor();
    assert.ok((await page.getByRole("alert").innerText()).length > 15);
    await a.close();
    const b = await launch("keys", { fresh: false });
    assert.equal(
      await b.page.evaluate(() => document.documentElement.dataset.theme),
      "light",
      "settings survive",
    );
    await b.close();
  },
};

const only = process.argv[2];
let failed = 0;
mkdirSync(FIX, { recursive: true });
await startVite();
for (const [name, f] of Object.entries(flows)) {
  if (only && !only.split(",").some((o) => name.includes(o))) continue;
  const t = performance.now();
  try {
    await f();
    console.log(`ok    ${name} (${((performance.now() - t) / 1000).toFixed(1)} s)`);
  } catch (e) {
    failed++;
    console.log(
      `FAIL  ${name}\n      ${String(e.stack ?? e)
        .split("\n")
        .slice(0, 7)
        .join("\n      ")}`,
    );
    await lastResort();
  }
}
stopVite();
process.exit(failed ? 1 : 0);

async function lastResort() {
  // Closes only the app this run started, through its own window.
  const { chromium } = await import("@playwright/test");
  const b = await chromium.connectOverCDP("http://127.0.0.1:9336", { timeout: 2000 }).catch(() => null);
  const page = b?.contexts()[0]?.pages()[0];
  page?.setDefaultTimeout(4000);
  const trace = await page
    ?.evaluate(() => (window.trace ? window.trace.join("; ") || "nothing" : "the page was loaded again"))
    .catch(() => "no answer");
  console.log(`      reached the window: ${trace}`);
  await page?.screenshot({ path: join(ROOT, ".fixtures/failure.png") }).catch(() => {});
  await page?.keyboard.press("Escape").catch(() => {});
  await page
    ?.locator(".win.close")
    .click({ timeout: 2000, force: true })
    .catch(() => {});
  await sleep(3000);
}
