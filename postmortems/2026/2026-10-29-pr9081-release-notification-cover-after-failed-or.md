---
pr: 9081
title: "fix(ios): release notification cover after failed or stalled opens"
date: 2026-10-29
area: "ios"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/notifications/PendingNotificationNavigationEffect.test.tsx"
  - "apps/web/src/features/notifications/PendingNotificationNavigationEffect.tsx"
  - "apps/web/src/features/notifications/notification-navigation.ts"
  - "apps/web/src/features/notifications/tests/channel-notification-navigation.test.ts"
  - "apps/web/src/lib/tauri/browser-test/cover.browser.e2e.ts"
  - "apps/web/src/lib/tauri/browser-test/index.html"
  - "apps/web/src/lib/tauri/browser-test/main.ts"
  - "apps/web/src/lib/tauri/browser-test/playwright.config.ts"
  - "apps/web/src/lib/tauri/browser-test/vite.config.ts"
  - "apps/web/src/lib/tauri/notification-launch.test.ts"
  - "apps/web/src/lib/tauri/notification-launch.ts"
  - "apps/web/src/routes/Root.tsx"
  - "docs/agent-guide/notifications.md"
severity: user-facing
source: enriched
---

# fix(ios): release notification cover after failed or stalled opens

[#9081](https://github.com/macro-inc/macro/pull/9081), merged 2026-10-29.

## Symptom

An iOS notification tap could leave the native cover visible indefinitely after a failed lookup or stalled route acknowledgment.

## Root cause

`ResultAsync.fromSafePromise` let lookup rejections bypass the navigation failure path. The eight-second fallback ran only at initial mount, leaving warm resumes without a deadline.

## Fix

The notification flow converts lookup and navigation failures to typed results so cleanup can acknowledge them. Each durable tap gets its own eight-second cover deadline, and timeout reveals the app while preserving the pending destination.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/notifications/PendingNotificationNavigationEffect.test.tsx`, `tests/channel-notification-navigation.test.ts`, `apps/web/src/lib/tauri/notification-launch.test.ts`, and `browser-test/cover.browser.e2e.ts` cover failures and cover recovery.

## Prior art

- [#8337](https://github.com/macro-inc/macro/pull/8337): Added direct channel-notification navigation on iOS.
