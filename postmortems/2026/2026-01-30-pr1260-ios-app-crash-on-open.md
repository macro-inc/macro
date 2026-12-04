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
source: backfilled
---

# fix[iOS]: app crash on open

[#1260](https://github.com/macro-inc/macro/pull/1260), merged 2026-01-30.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

tauri-plugin-app-events was crashing the app. Replaced the plugin with a native iOS lifecycle observer, which triggers a Rust FFI to trigger the javascript heartbeat check.

> The iOS plugin called trigger() — a Tauri Plugin base class method — from a NotificationCenter observer.
> Unlike Android, where the Plugin class provides lifecycle hooks (onResume()/onPause()) that Tauri calls when
> its internal state is ready, iOS has no such hooks. The plugin used NotificationCenter as a substitute, but
> trigger() assumes it's being called from within Tauri's managed lifecycle. When called from an external
> notification callback, the Plugin's internal event dispatcher could be null, causing a null pointer
> dereference (EXC_BAD_ACCESS at 0x0).

Note that there is a [Tauri PR](https://github.com/tauri-apps/tauri/pull/14523) to solve the issue that this heartbeat method resolves. When that is merged we should use that handler for web content process termination instead of the heartbeat method.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
