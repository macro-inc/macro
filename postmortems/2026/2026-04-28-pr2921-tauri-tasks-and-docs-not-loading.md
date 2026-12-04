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
source: enriched
---

# fix[tauri]: tasks and docs not loading

[#2921](https://github.com/macro-inc/macro/pull/2921), merged 2026-04-28.

## Symptom

Task and Markdown files could fail to load in the Tauri client.

## Root cause

`TauriWebSocketWrapper` attached its listener after the connect call resolved. Initial server messages could arrive before registration and be dropped.

## Fix

`tauri-websocket.ts` registers the IPC message handler before invoking the plugin connection. `service-sync/client.ts` also supplies the sync Origin on the affected Tauri requests.

## How it was found

The PR body identifies a known Tauri WebSocket plugin race.

## Prevention

No new regression test added.

## Prior art

- [#873](https://github.com/macro-inc/macro/pull/873): addressed the Origin header for Tauri sync requests.
