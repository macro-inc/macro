---
pr: 1260
title: "fix[iOS]: app crash on open"
date: 2026-01-30
area: "unknown"
crates: []
paths:
  - "js/app/packages/app/component/Soup.tsx"
  - "js/app/tauri/Cargo.lock"
  - "js/app/tauri/src-tauri/Cargo.toml"
  - "js/app/tauri/src-tauri/capabilities/mobile.json"
  - "js/app/tauri/src-tauri/gen/apple/Sources/app/main.mm"
  - "js/app/tauri/src-tauri/src/lib.rs"
severity: user-facing
source: enriched
---

# fix[iOS]: app crash on open

[#1260](https://github.com/macro-inc/macro/pull/1260), merged 2026-01-30.

## Symptom

The iOS app could crash on open with `EXC_BAD_ACCESS` at a null address.

## Root cause

The app events plugin invoked Tauri's `trigger()` from a `NotificationCenter` callback that could run without an initialized event dispatcher.

## Fix

`main.mm` observes the iOS lifecycle directly and calls a Rust FFI entry point in `src/lib.rs` to trigger the JavaScript heartbeat. The patch removes the app events plugin and its mobile capability while retaining webview recovery when the heartbeat goes unanswered.

## How it was found

The PR records a null-pointer `EXC_BAD_ACCESS` and identifies the plugin callback as the source.

## Prevention

No new regression test added.

## Prior art

- [#1245](https://github.com/macro-inc/macro/pull/1245): Earlier fix for a blank iOS webview on reopen that introduced the recovery path.
