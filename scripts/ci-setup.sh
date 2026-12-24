#!/usr/bin/env bash
# SPDX-License-Identifier: AGPL-3.0-only
# Copyright (C) 2026 Waseem Anjum

# The RAW decoder is a separate program that Tauri bundles, so it has to exist first.
set -euo pipefail
pnpm raw-helper
