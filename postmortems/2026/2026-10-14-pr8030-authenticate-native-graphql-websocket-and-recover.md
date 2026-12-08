---
pr: 8030
title: "fix(realtime): authenticate native GraphQL websocket and recover in place"
date: 2026-10-14
area: "realtime"
crates:
  - "collaboration"
  - "web"
paths:
  - "apps/web/patches/graphql-ws%406.2.0.patch"
  - "apps/web/src/lib/service-clients/service-storage/graphql-soup-websocket.test.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql-soup-websocket.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql-soup.test.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql-soup.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql-ws-recovery.test.ts"
  - "bun.lock"
  - "nix-support/node_modules-hashes.json"
  - "package.json"
  - "packages/collaboration/src/websocket/platform/tauri-websocket.test.ts"
  - "packages/collaboration/src/websocket/platform/tauri-websocket.ts"
severity: user-facing
source: enriched
---

# fix(realtime): authenticate native GraphQL websocket and recover in place

[#8030](https://github.com/macro-inc/macro/pull/8030), merged 2026-10-14.

## Symptom

On iOS, live GraphQL updates could fail to connect or stay disconnected until refresh.

## Root cause

The webview socket could not read the native cookie jar, the native wrapper dropped the requested subprotocol, and a rejected async URL left the connection promise pending. Exhausted retries also left the same client unable to recover promptly.

## Fix

Select the native WebSocket transport and forward the requested subprotocol. Patch async URL rejection handling and rebuild the subscription client after terminal errors.

## How it was found

_not recorded_

## Prevention

Added native WebSocket, connection, and recovery coverage in `tauri-websocket.test.ts`, `graphql-soup-websocket.test.ts`, and `graphql-ws-recovery.test.ts`.

## Prior art

None found.
