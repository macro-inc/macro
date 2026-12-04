---
pr: 9213
title: "fix(notifications): preserve back navigation after cold push launches"
date: 2026-10-30
area: "notifications"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/components/app/split-layout/tests/fixtures.ts"
  - "apps/web/src/features/notifications/notification-navigation-intent.test.ts"
  - "apps/web/src/features/notifications/notification-navigation-intent.ts"
  - "apps/web/src/features/notifications/tests/channel-notification-navigation.test.ts"
  - "apps/web/src/routes/BasePath.test.tsx"
  - "docs/agent-guide/notifications.md"
severity: user-facing
source: backfilled
---

# fix(notifications): preserve back navigation after cold push launches

[#9213](https://github.com/macro-inc/macro/pull/9213), merged 2026-10-30.

## Symptom

_not recorded_

## Root cause

A cold push-notification launch opened a channel as the only pane. With no pane behind it, the mobile header hid the Back chevron.

## Fix

- Keep Home behind the initial channel destination so Back and swipe-back return to Home.
- Preserve recipient-account checks and the tapped message target.
- Add a regression covering the cold launch and return through the mobile pane stack, record the launch pane count on the notification trace, and update native notification guidance.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/components/app/split-layout/tests/fixtures.ts`
- `apps/web/src/features/notifications/notification-navigation-intent.test.ts`
- `apps/web/src/features/notifications/tests/channel-notification-navigation.test.ts`
- `apps/web/src/routes/BasePath.test.tsx`

## Prior art

_not recorded_
