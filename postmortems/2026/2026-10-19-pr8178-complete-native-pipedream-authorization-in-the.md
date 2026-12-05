---
pr: 8178
title: "fix(connectors): complete native Pipedream authorization in the browser"
date: 2026-10-19
area: "connectors"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/pipedream-connect.html"
  - "apps/web/src/lib/core/auth/logout.ts"
  - "apps/web/src/lib/core/pipedream/connect-browser.test.ts"
  - "apps/web/src/lib/core/pipedream/connect-browser.ts"
  - "apps/web/src/lib/core/pipedream/connect-callback.test.ts"
  - "apps/web/src/lib/core/pipedream/connect-callback.ts"
  - "apps/web/src/lib/core/pipedream/connect-native.test.tsx"
  - "apps/web/src/lib/core/pipedream/connect-native.tsx"
  - "apps/web/src/lib/queries/pipedream-connectors.test.ts"
  - "apps/web/src/lib/queries/pipedream-connectors.ts"
  - "apps/web/src/lib/tauri/navigation.test.ts"
  - "apps/web/src/lib/tauri/navigation.ts"
  - "apps/web/vite.base.ts"
  - "docs/agent-guide/ai-chat.md"
  - "docs/agent-guide/media/pipedream/browser-return.png"
  - "docs/agent-guide/media/pipedream/native-waiting.png"
  - "docs/agent-guide/settings.md"
severity: user-facing
source: enriched
---

# fix(connectors): complete native Pipedream authorization in the browser

[#8178](https://github.com/macro-inc/macro/pull/8178), merged 2026-10-19.

## Symptom

Pipedream authorization could not complete in the desktop app.

## Root cause

The native navigation plugin opened external OAuth popups in the system browser, which broke the embedded iframe's callback channel.

## Fix

Run consent on a standalone browser page and use a one-use callback to complete the waiting native session. Clear pending callback state on cancel, logout, or timeout, and retain server-side ownership checks.

## How it was found

_not recorded_

## Prevention

`lib/core/pipedream/connect-browser.test.ts`, `connect-callback.test.ts`, and `connect-native.test.tsx` cover handoff and callback handling. `lib/tauri/navigation.test.ts` covers native routing.

## Prior art

None found.
