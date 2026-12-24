// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

// Start time and idle memory of the release app: node e2e/footprint.mjs
import { execFileSync } from "node:child_process";
import { join } from "node:path";
import { ROOT, sleep } from "./app.mjs";

process.env.KL_EXE ??= join(ROOT, "target/release/keeperlight.exe");
const { launch } = await import("./app.mjs?release");
/** Private bytes of the app and every process below it. */
const memory = (pid) =>
  execFileSync("powershell", [
    "-NoProfile",
    "-Command",
    `$a=Get-CimInstance Win32_Process|Select ProcessId,ParentProcessId; $ids=@(${pid}); for($i=0;$i -lt $ids.Count;$i++){$ids+=@($a|?{$_.ParentProcessId -eq $ids[$i]}|%{$_.ProcessId})}; $p=Get-Process -Id $ids -EA 0; $s=[int](($p|Measure-Object PrivateMemorySize64 -Sum).Sum/1MB); $o=[int]((Get-Process -Id ${pid}).PrivateMemorySize64/1MB); "$s MB in $($p.Count) processes, $o MB of it in keeperlight.exe"`,
  ])
    .toString()
    .trim();
for (let i = 0; i < 4; i++) {
  const a = await launch("footprint", { fresh: i === 0 });
  console.log(`start ${i + 1}: usable window after ${a.ready.toFixed(0)} ms`);
  if (i === 3) {
    await sleep(8000);
    console.log(`idle on the start screen: ${memory(a.child.pid)}`);
    await a.page
      .getByRole("button", { name: /sample shoot/i })
      .first()
      .click();
    await a.page.waitForSelector('.pane[data-state="ready"]');
    await sleep(10000);
    console.log(`idle with the sample open: ${memory(a.child.pid)}`);
  }
  await a.close();
}
process.exit(0);
