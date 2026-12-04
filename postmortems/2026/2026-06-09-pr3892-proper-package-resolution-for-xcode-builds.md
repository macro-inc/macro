---
pr: 3892
title: "fix(tauri): proper package resolution for xcode builds"
date: 2026-06-09
area: "tauri"
crates: []
paths:
  - "js/app/justfile"
  - "js/app/scripts/prepare-tauri-ios-api.mjs"
  - "js/app/tauri/src-tauri/gen/apple/app_iOS/Info.plist"
severity: user-facing
source: enriched
---

# fix(tauri): proper package resolution for xcode builds

[#3892](https://github.com/macro-inc/macro/pull/3892), merged 2026-06-09.

## Symptom

Clean iOS Xcode builds failed with missing CallKit plugin or Tauri package products.

## Root cause

Xcode resolved Swift packages before the Rust build script generated the local CallKit dependency under `.tauri/tauri-api`.

## Fix

Add `js/app/scripts/prepare-tauri-ios-api.mjs` to copy the resolved Tauri crate's iOS Swift package into the plugin directory. Run it before the iOS development and build recipes in `js/app/justfile`.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
