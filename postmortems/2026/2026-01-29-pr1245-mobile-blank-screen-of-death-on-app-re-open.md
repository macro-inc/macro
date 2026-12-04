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
source: backfilled
---

# fix[mobile]: blank screen of death on app re-open

[#1245](https://github.com/macro-inc/macro/pull/1245), merged 2026-01-29.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

When the iOS app is backgrounded for 5+ minutes, iOS kills the WKWebView content process to reclaim memory. The
  native shell stays intact, so on resume the app appears to load but renders a blank screen — the web content is gone.

  This adds a heartbeat mechanism to detect and recover from this state:

  1. On app resume, the Rust side emits a heartbeat_ping event to the JS context
  2. If JS is alive, it responds by invoking heartbeat_response back to Rust
  3. If no response arrives within 1 second, the content process is assumed dead and the webview is natively reloaded

  Uses tauri-plugin-app-events for the iOS resume lifecycle hook. A generation counter prevents race conditions from rapid resume events (e.g. control center, notification shade).

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
