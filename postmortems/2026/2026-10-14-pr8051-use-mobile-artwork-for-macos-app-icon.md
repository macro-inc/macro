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
source: backfilled
---

# fix(desktop): use mobile artwork for macOS app icon

[#8051](https://github.com/macro-inc/macro/pull/8051), merged 2026-10-14.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Use the mobile artwork in a macOS Icon Composer asset with a legacy fallback to prevent Tahoe’s extra icon enclosure at different display scales.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
