---
pr: 8207
title: "fix(tauri): reconnect websockets after read errors and handle dropped IPC promises"
date: 2026-10-21
area: "tauri"
crates:
  - "collaboration"
  - "web"
paths:
  - ".agents/rules/web/architecture.md"
  - "apps/web/src/features/settings/Account.tsx"
  - "apps/web/src/lib/graphql-cache/host/tauri-host.test.ts"
  - "apps/web/src/lib/graphql-cache/host/tauri-host.ts"
  - "apps/web/src/lib/tauri/http-plugin.test.ts"
  - "apps/web/src/lib/tauri/native-updates.ts"
  - "apps/web/src/lib/tauri/navigation.ts"
  - "packages/collaboration/src/websocket/platform/tauri-websocket.test.ts"
  - "packages/collaboration/src/websocket/platform/tauri-websocket.ts"
  - "rules/ast-grep/ts-tauri-ipc-promise-handled.yml"
  - "rules/ast-grep/tsx-tauri-ipc-promise-handled.yml"
severity: user-facing
source: enriched
---

# fix(tauri): reconnect websockets after read errors and handle dropped IPC promises

[#8207](https://github.com/macro-inc/macro/pull/8207), merged 2026-10-21.

## Symptom

Native WebSockets could stay apparently open after a read failed. Rejected IPC operations could also interrupt cleanup.

## Root cause

The native socket plugin emitted read failures as strings, but exhaustive matching in `tauri-websocket.ts` threw on that shape before error and close handling could run.

## Fix

Handle read failures and unknown messages without throwing from the IPC callback, emit abnormal closure, and allow recovery. Handle rejected invoke and unlisten operations in the native adapters.

## How it was found

_not recorded_

## Prevention

`tauri-websocket.test.ts` covers the socket failure path, and `tauri-host.test.ts` and `http-plugin.test.ts` cover native adapter behavior. The TS and TSX `tauri-ipc-promise-handled` ast-grep rules require IPC promise handling.

## Prior art

- [#8030](https://github.com/macro-inc/macro/pull/8030): Addressed native GraphQL WebSocket authentication and recovery.
