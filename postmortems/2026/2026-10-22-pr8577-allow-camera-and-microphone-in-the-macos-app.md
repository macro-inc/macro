---
pr: 8577
title: "fix(desktop): allow camera and microphone in the macOS app"
date: 2026-10-22
area: "desktop"
crates:
  - "web"
paths:
  - "apps/web/tauri/desktop-cef/AGENTS.md"
  - "apps/web/tauri/desktop-cef/entitlements.plist"
  - "apps/web/tauri/src-tauri/README.md"
  - "apps/web/tauri/src-tauri/icons/macos/Info.plist"
  - "apps/web/tauri/src-tauri/icons/macos/regenerate.sh"
severity: user-facing
source: enriched
---

# fix(desktop): allow camera and microphone in the macOS app

[#8577](https://github.com/macro-inc/macro/pull/8577), merged 2026-10-22.

## Symptom

Video calls in the macOS desktop app could not access the camera or microphone.

## Root cause

The generated app lacked the required usage descriptions and the hardened runtime entitlements for capture.

## Fix

`desktop-cef/entitlements.plist` adds camera and audio-input entitlements. `icons/macos/Info.plist` declares camera and microphone usage.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
