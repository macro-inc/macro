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
source: backfilled
---

# fix(desktop): play H.264, HEVC, and AAC video in the macOS app

[#9222](https://github.com/macro-inc/macro/pull/9222), merged 2026-10-30.

## Symptom

_not recorded_

## Root cause

The macOS app renders with CEF, and the prebuilt CEF distributions it downloads are built without proprietary codecs. H.264, HEVC, and AAC media (most uploaded videos, including screen and phone recordings) fail to play.

## Fix

- `desktop-cef/cef-codecs.json` pins the CEF version and the published codec-enabled distribution.
- A generated `Build CEF with codecs` workflow builds that CEF version from source with `proprietary_codecs=true` and `ffmpeg_branding=Chrome` on the large macOS runner and publishes the minimal distribution as a prerelease asset. It runs when the manifest changes on a PR, and skips versions already published.
- The Nix DMG build fetches the pinned distribution and lays it out where `cef-dll-sys` and the CEF Tauri CLI read it, instead of downloading from the CEF CDN.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
