---
pr: 9208
title: "fix(calls): share a screen or window from the macOS app"
date: 2026-11-02
area: "calls"
crates:
  - "web"
paths:
  - "apps/web/native-commands.json"
  - "apps/web/src/features/channel/Call/CallContext.tsx"
  - "apps/web/src/features/channel/Call/ScreenSourcePicker.tsx"
  - "apps/web/src/features/channel/Call/desktop-screen-capture.ts"
  - "apps/web/src/features/channel/Call/screen-share-error.ts"
  - "apps/web/src/features/channel/Call/screen-share.ts"
  - "apps/web/src/features/channel/Call/tests/screen-share.test.ts"
  - "apps/web/src/features/channel/Call/tests/screen-source-picker.test.tsx"
  - "apps/web/src/lib/i18n/locales/en.ts"
  - "apps/web/src/lib/i18n/locales/en/calls.ts"
  - "apps/web/tauri/Cargo.lock"
  - "apps/web/tauri/desktop-cef/AGENTS.md"
  - "apps/web/tauri/desktop-cef/Cargo.lock"
  - "apps/web/tauri/desktop-cef/Cargo.toml"
  - "apps/web/tauri/desktop-cef/src/main.rs"
  - "apps/web/tauri/src-tauri/Cargo.toml"
  - "apps/web/tauri/src-tauri/src/lib.rs"
  - "apps/web/tauri/src-tauri/src/screen_capture.rs"
  - "docs/agent-guide/calls.md"
  - "flake.lock"
  - "flake.nix"
  - "nix/tauri-desktop.nix"
severity: user-facing
source: enriched
---

# fix(calls): share a screen or window from the macOS app

[#9208](https://github.com/macro-inc/macro/pull/9208), merged 2026-11-02.

## Symptom

Screen sharing in macOS desktop calls did nothing.

## Root cause

The app's CEF Alloy runtime had no desktop picker for the browser display-media API, so its request rejected.

## Fix

Add a native screen and window picker with explicit user selection, then publish the selected screen-share track from `CallContext.tsx`. Keep the browser picker when the native integration is unavailable.

## How it was found

_not recorded_

## Prevention

Cover picker and share behavior in `apps/web/src/features/channel/Call/tests/screen-source-picker.test.tsx` and `screen-share.test.ts`.

## Prior art

None found.
