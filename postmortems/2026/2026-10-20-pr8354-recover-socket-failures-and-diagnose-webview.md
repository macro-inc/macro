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
source: enriched
---

# fix(ios): recover socket failures and diagnose webview reloads

[#8354](https://github.com/macro-inc/macro/pull/8354), merged 2026-10-20.

## Symptom

A native websocket read error could prevent reconnection. A failing draft write could reject before rollback finished and lose its original error.

## Root cause

The socket wrapper expected an object even when native delivery passed an error string. The IndexedDB draft store rejected immediately when execution failed.

## Fix

The native wrapper handles read and send errors as one abnormal close so existing reconnection can run. `local-draft-store.ts` waits for abort before rejecting with the underlying error. Native lifecycle counters report WebView starts and reload dispatches.

## How it was found

The two defects were reproduced independently during a reported reload investigation.

## Prevention

`packages/collaboration/src/websocket/platform/tauri-websocket.test.ts` and `queries/email/local-draft-store.test.ts` cover transport errors and rollback.

## Prior art

None found.
