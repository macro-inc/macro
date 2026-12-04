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
source: backfilled
---

# fix(connectors): complete native Pipedream authorization in the browser

[#8178](https://github.com/macro-inc/macro/pull/8178), merged 2026-10-19.

## Symptom

_not recorded_

## Root cause

Pipedream connections fail on desktop because the native navigation plugin opens external OAuth popups in the system browser, breaking the embedded iframe's return channel.

Requested in [Pipedream broke](https://macro.com/app/task/01a14639-b0d2-7ba5-9aa5-57c612f0af2f).

## Fix

Native connections open a standalone Macro handoff page in the system browser using the existing opener plugin. Pipedream consent runs there. **Return to Macro** sends the account ID and one-use state back to the waiting native session; the existing backend verifies ownership before saving the connection. The active chat and route stay in place.

The short-lived token travels in the handoff URL fragment, which the page removes immediately. No Macro browser login is required. Web connections keep their embedded flow.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/core/pipedream/connect-browser.test.ts`
- `apps/web/src/lib/core/pipedream/connect-callback.test.ts`
- `apps/web/src/lib/core/pipedream/connect-native.test.tsx`
- `apps/web/src/lib/queries/pipedream-connectors.test.ts`
- `apps/web/src/lib/tauri/navigation.test.ts`

## Prior art

_not recorded_
