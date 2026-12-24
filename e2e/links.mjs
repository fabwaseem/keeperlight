// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

// Makes a folder of 5,000 real camera files without using disk space, through hard links:
//   node e2e/links.mjs <folder with RAW samples> <new folder> [count]
import { linkSync, mkdirSync, readdirSync } from "node:fs";
import { extname, join } from "node:path";

const [from, to, count = "5000"] = process.argv.slice(2);
const files = readdirSync(from).sort();
mkdirSync(to, { recursive: true });
for (let i = 0; i < Number(count); i++) {
  const f = files[i % files.length];
  linkSync(join(from, f), join(to, `K_${String(i).padStart(5, "0")}${extname(f)}`));
}
console.log(`${count} files from ${files.length} originals`);
