---
pr: 8051
title: "fix(desktop): use mobile artwork for macOS app icon"
date: 2026-10-14
area: "desktop"
crates:
  - "web"
paths:
  - "apps/web/tauri/src-tauri/README.md"
  - "apps/web/tauri/src-tauri/icons/macos/Assets.car"
  - "apps/web/tauri/src-tauri/icons/macos/Info.plist"
  - "apps/web/tauri/src-tauri/icons/macos/Macro.icns"
  - "apps/web/tauri/src-tauri/icons/macos/Macro.icon/Assets/mobile.png"
  - "apps/web/tauri/src-tauri/icons/macos/Macro.icon/icon.json"
  - "apps/web/tauri/src-tauri/icons/macos/regenerate.sh"
  - "apps/web/tauri/src-tauri/tauri.macos.conf.json"
  - "nix/tauri-desktop.nix"
severity: user-facing
source: enriched
---

# fix(desktop): use mobile artwork for macOS app icon

[#8051](https://github.com/macro-inc/macro/pull/8051), merged 2026-10-14.

## Symptom

macOS Tahoe could add an extra enclosure around the desktop app icon at some display scales.

## Root cause

_not recorded_

## Fix

Package the mobile icon artwork as the macOS Icon Composer asset and its legacy ICNS fallback. Wire the assets and plist through `tauri.macos.conf.json` and include that config in `nix/tauri-desktop.nix`.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
