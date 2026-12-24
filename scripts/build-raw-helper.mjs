// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

// Builds the stand-alone RAW decoder and puts it where Tauri bundles it from.
import { execFileSync } from "node:child_process";
import { copyFileSync, mkdirSync } from "node:fs";

const triple = execFileSync("rustc", ["--print", "host-tuple"], { encoding: "utf8" }).trim();
execFileSync("cargo", ["build", "--release", "-p", "keeperlight-raw"], { stdio: "inherit" });
mkdirSync("src-tauri/binaries", { recursive: true });
const ext = process.platform === "win32" ? ".exe" : "";
copyFileSync(`target/release/keeperlight-raw${ext}`, `src-tauri/binaries/keeperlight-raw-${triple}${ext}`);
console.log("raw helper ready");
