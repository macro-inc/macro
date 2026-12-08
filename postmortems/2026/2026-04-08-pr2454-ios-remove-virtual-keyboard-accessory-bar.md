---
pr: 2454
title: "fix[ios]: remove virtual keyboard accessory bar"
date: 2026-04-08
area: "unknown"
crates: []
paths:
  - "js/app/tauri/Cargo.lock"
  - "js/app/tauri/Cargo.toml"
  - "js/app/tauri/input_accessory_plugin/.gitignore"
  - "js/app/tauri/input_accessory_plugin/Cargo.toml"
  - "js/app/tauri/input_accessory_plugin/build.rs"
  - "js/app/tauri/input_accessory_plugin/ios/Package.swift"
  - "js/app/tauri/input_accessory_plugin/ios/Sources/InputAccessoryPlugin.swift"
  - "js/app/tauri/input_accessory_plugin/src/lib.rs"
  - "js/app/tauri/src-tauri/Cargo.toml"
  - "js/app/tauri/src-tauri/src/lib.rs"
severity: user-facing
source: enriched
---

# fix[ios]: remove virtual keyboard accessory bar

[#2454](https://github.com/macro-inc/macro/pull/2454), merged 2026-04-08.

## Symptom

On iOS, text inputs showed a toolbar above the keyboard with Done and previous and next controls.

## Root cause

`WKWebView` supplied its default input accessory view.

## Fix

The iOS `input_accessory_plugin` removes the accessory view at webview startup. `src-tauri/src/lib.rs` registers the plugin for iOS.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
