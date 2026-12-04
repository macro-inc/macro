---
pr: 8354
title: "fix(ios): recover socket failures and diagnose webview reloads"
date: 2026-10-20
area: "ios"
crates:
  - "collaboration"
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/lib/queries/email/local-draft-store.test.ts"
  - "apps/web/src/lib/queries/email/local-draft-store.ts"
  - "apps/web/src/observability/browser.test.ts"
  - "apps/web/src/observability/browser.ts"
  - "apps/web/src/observability/desktop.ts"
  - "apps/web/src/observability/native-lifecycle.test.ts"
  - "apps/web/src/observability/native-lifecycle.ts"
  - "apps/web/tauri/macro_bundle_updater_plugin/src/inbound/plugin.rs"
  - "apps/web/tauri/src-tauri/README.md"
  - "apps/web/tauri/src-tauri/src/diagnostics.rs"
  - "apps/web/tauri/src-tauri/src/diagnostics/test.rs"
  - "apps/web/tauri/src-tauri/src/lib.rs"
  - "apps/web/tauri/src-tauri/src/macos_notification_permission/activation.rs"
  - "apps/web/tauri/src-tauri/tauri.android.conf.json"
  - "docs/agent-guide/email.md"
  - "packages/collaboration/src/websocket/README.md"
  - "packages/collaboration/src/websocket/platform/tauri-websocket.test.ts"
  - "packages/collaboration/src/websocket/platform/tauri-websocket.ts"
severity: user-facing
source: backfilled
---

# fix(ios): recover socket failures and diagnose webview reloads

[#8354](https://github.com/macro-inc/macro/pull/8354), merged 2026-10-20.

## Symptom

_not recorded_

## Root cause

Native WebSocket read errors arrive as strings, but the wrapper treated every
message as an object and threw before notifying its reconnecting caller. Email
draft request failures also rejected before IndexedDB rollback completed,
discarding the underlying storage error.

Both defects reproduce independently of the reported Calendar reload. The cause
of that full reload remains unconfirmed; this PR adds evidence to distinguish
future reloads. The scrolling/mention fix already merged in #8329 is excluded.

## Fix

Native read/send failures close the wrapper once with code 1006, allowing the
existing reconnect path to recover. Draft transactions reject after abort
completes, preserving the original error without replaying a started transaction.

Launch-scoped native counters survive replacement of the WebView. Each frontend
startup reports the native launch ID, loaded bundle build, WebContent termination
history where supported, and updater reload dispatch history. Existing native
reload behavior is preserved.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/queries/email/local-draft-store.test.ts`
- `apps/web/src/observability/browser.test.ts`
- `apps/web/src/observability/native-lifecycle.test.ts`
- `packages/collaboration/src/websocket/platform/tauri-websocket.test.ts`

## Prior art

_not recorded_
