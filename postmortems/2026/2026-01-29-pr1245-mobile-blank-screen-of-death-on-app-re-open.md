---
pr: 1245
title: "fix[mobile]: blank screen of death on app re-open"
date: 2026-01-29
area: "unknown"
crates: []
paths:
  - "js/app/packages/tauri/src/TauriProvider.tsx"
  - "js/app/packages/tauri/src/heartbeat.ts"
  - "js/app/tauri/Cargo.lock"
  - "js/app/tauri/src-tauri/Cargo.toml"
  - "js/app/tauri/src-tauri/capabilities/mobile.json"
  - "js/app/tauri/src-tauri/src/lib.rs"
severity: user-facing
source: enriched
---

# fix[mobile]: blank screen of death on app re-open

[#1245](https://github.com/macro-inc/macro/pull/1245), merged 2026-01-29.

## Symptom

The iOS app could show a blank screen after returning from the background.

## Root cause

iOS could reclaim the WKWebView content process while leaving the native shell running.

## Fix

On resume, emit a heartbeat from `js/app/tauri/src-tauri/src/lib.rs` and answer from the frontend listener registered by `TauriProvider.tsx`. Reload the webview after one second without a response, using a generation counter to guard against overlapping resume events.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
