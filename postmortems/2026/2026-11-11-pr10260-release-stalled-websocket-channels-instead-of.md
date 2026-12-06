---
pr: 10260
title: "fix(desktop): release stalled websocket channels instead of buffering forever"
date: 2026-11-11
area: "desktop"
crates:
  - "collaboration"
paths:
  - "packages/collaboration/src/websocket/platform/tauri-websocket.test.ts"
  - "packages/collaboration/src/websocket/platform/tauri-websocket.ts"
severity: user-facing
source: enriched
---

# fix(desktop): release stalled websocket channels instead of buffering forever

[#10260](https://github.com/macro-inc/macro/pull/10260), merged 2026-11-11.

## Symptom

The desktop JavaScript heap could grow from hundreds of megabytes to over two gigabytes during a session.

## Root cause

Tauri `Channel` buffers later messages behind a missing index. The socket recovery path replayed messages without replacing the live channel that remained blocked.

## Fix

`packages/collaboration/src/websocket/platform/tauri-websocket.ts` detects live channels that remain behind recovered messages and reconnects them. Closing a socket unregisters the callback so the buffer can be collected.

## How it was found

Desktop runtime samples showed steadily rising heap usage over hours.

## Prevention

`packages/collaboration/src/websocket/platform/tauri-websocket.test.ts` covers recovery and stalled-channel cleanup.

## Prior art

- [#8354](https://github.com/macro-inc/macro/pull/8354): Earlier native socket recovery and webview diagnostics.
