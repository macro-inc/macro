---
pr: 2921
title: "fix[tauri]: tasks and docs not loading"
date: 2026-04-28
area: "unknown"
crates: []
paths:
  - "js/app/packages/service-clients/service-sync/client.ts"
  - "js/app/packages/websocket/platform/tauri-websocket.ts"
  - "js/app/tauri/src-tauri/src/lib.rs"
severity: user-facing
source: backfilled
---

# fix[tauri]: tasks and docs not loading

[#2921](https://github.com/macro-inc/macro/pull/2921), merged 2026-04-28.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

[Known Tauri bug](https://github.com/tauri-apps/plugins-workspace/issues/3152), creates race condition where a websocket connection can miss initial messages, which was leading to failure to load tasks and markdown files.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
