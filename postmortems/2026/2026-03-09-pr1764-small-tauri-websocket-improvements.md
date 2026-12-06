---
pr: 1764
title: "fix: small tauri websocket improvements"
date: 2026-03-09
area: "repo"
crates: []
paths:
  - "js/app/packages/app/component/split-layout/layoutManager.ts"
  - "js/app/packages/core/component/LexicalMarkdown/context/FloatingMenuContext.tsx"
  - "js/app/packages/websocket/core/websocket.ts"
  - "js/app/packages/websocket/platform/tauri-websocket.ts"
  - "js/app/tauri/src-tauri/gen/apple/app_iOS/Info.plist"
severity: user-facing
source: enriched
---

# fix: small tauri websocket improvements

[#1764](https://github.com/macro-inc/macro/pull/1764), merged 2026-03-09.

## Symptom

Tauri WebSockets could fail to reconnect after a connection or send error, and a socket
that was already closed could escape heartbeat cleanup.

## Root cause

`TauriWebSocketWrapper` omitted the close event after failure, and its synchronous send
error handling did not observe rejected promises. The heartbeat only checked closing
state.

## Fix

`js/app/packages/websocket/platform/tauri-websocket.ts` emits error and close events for
failures, sets closed state on send rejection, and marks clean server closes
accordingly. `js/app/packages/websocket/core/websocket.ts` cleans up when the underlying
socket is already closed.

## How it was found

Mobile error logs also surfaced the split lookup assertion and floating-menu warning
fixed alongside the socket changes.

## Prevention

The PR body records a test suite for `TauriWebSocketWrapper`.

## Prior art

None found.
