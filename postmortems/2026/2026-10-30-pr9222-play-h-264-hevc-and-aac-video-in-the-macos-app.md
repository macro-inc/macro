---
pr: 9222
title: "fix(desktop): play H.264, HEVC, and AAC video in the macOS app"
date: 2026-10-30
area: "desktop"
crates:
  - "web"
paths:
  - ".github/workflows/build_cef_codecs.yml"
  - "apps/web/tauri/desktop-cef/AGENTS.md"
  - "apps/web/tauri/desktop-cef/cef-codecs.json"
  - "nix/tauri-desktop.nix"
  - "tooling/xtask/crates/xtask_workflows/src/workflows.rs"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/build_cef_codecs.rs"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/build_cef_codecs/test.rs"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/scripts/build_cef_codecs.sh"
severity: user-facing
source: enriched
---

# fix(desktop): play H.264, HEVC, and AAC video in the macOS app

[#9222](https://github.com/macro-inc/macro/pull/9222), merged 2026-10-30.

## Symptom

H.264, HEVC, and AAC media failed to play in the macOS desktop app.

## Root cause

The app consumed a prebuilt CEF distribution without proprietary codecs.

## Fix

Pin a codec-enabled CEF artifact in `desktop-cef/cef-codecs.json` and build it with the generated `build_cef_codecs.yml` workflow. Fetch and lay it out for the DMG build in `nix/tauri-desktop.nix`.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
