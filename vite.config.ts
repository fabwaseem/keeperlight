// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

import tailwindcss from "@tailwindcss/vite";
import react from "@vitejs/plugin-react";
import { defineConfig } from "vite";

export default defineConfig({
  plugins: [react(), tailwindcss()],
  clearScreen: false,
  server: {
    port: 1436,
    strictPort: true,
    watch: {
      ignored: [
        "**/src-tauri/**",
        "**/target/**",
        "**/.fixtures/**",
        "**/.webview2/**",
        "**/docs/**",
        "**/raw-helper/**",
      ],
    },
  },
  build: { target: "es2023", chunkSizeWarningLimit: 900, assetsInlineLimit: 0 },
});
