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
source: backfilled
---

# fix(ios): release notification cover after failed or stalled opens

[#9081](https://github.com/macro-inc/macro/pull/9081), merged 2026-10-29.

## Symptom

_not recorded_

## Root cause

An uncached notification lookup can reject while an iOS push tap is opening. The lookup was wrapped in `ResultAsync.fromSafePromise`, so the rejection bypassed navigation's error handler and native acknowledgment. The opaque native cover could then remain indefinitely on a warm resume: the existing eight-second fallback only ran at app mount. A handler that settles without applying a route can also leave the cover waiting.

## Fix

- Return typed errors for failed notification lookups and destination navigation so the existing failure cleanup acknowledges the tap and shows the error toast.
- Give each received durable iOS tap an eight-second cover deadline, including stalled route acknowledgments. Timeout reveals the app without consuming its destination; duplicate deliveries keep their original deadline, and newer taps replace it.
- Record cover timeout on the notification-open trace, add regression coverage for failure recovery and receipt lifetimes, and update the notification guidance.

Browser bridge simulation: [cover while acknowledgment waits](https://gab-dev.tail90e751.ts.net/notification-cover-recovery/covered.png) → [usable controls after the deadline](https://gab-dev.tail90e751.ts.net/notification-cover-recovery/recovered.png). These labelled fixtures exercise the frontend with simulated IPC; they are not iOS screenshots.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/notifications/PendingNotificationNavigationEffect.test.tsx`
- `apps/web/src/features/notifications/tests/channel-notification-navigation.test.ts`
- `apps/web/src/lib/tauri/browser-test/cover.browser.e2e.ts`
- `apps/web/src/lib/tauri/browser-test/index.html`
- `apps/web/src/lib/tauri/browser-test/main.ts`
- `apps/web/src/lib/tauri/browser-test/playwright.config.ts`
- `apps/web/src/lib/tauri/browser-test/vite.config.ts`
- `apps/web/src/lib/tauri/notification-launch.test.ts`

## Prior art

_not recorded_
