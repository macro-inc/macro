---
pr: 11408
title: "fix(notifications): hide sidebar unread counts by default"
date: 2026-11-19
area: "notifications"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/components/app/use-navigation-unread.test.tsx"
  - "apps/web/src/components/app/use-navigation-unread.ts"
  - "apps/web/src/lib/core/constant/featureFlags.ts"
  - "docs/agent-guide/navigation.md"
  - "docs/agent-guide/notifications.md"
severity: user-facing
source: backfilled
---

# fix(notifications): hide sidebar unread counts by default

[#11408](https://github.com/macro-inc/macro/pull/11408), merged 2026-11-19.

## Symptom

_not recorded_

## Root cause

Sidebar unread numbers can be inaccurate. Hide them on desktop and mobile
while their accuracy is investigated.

## Fix

- Gate the shared navigation count behind
  `VITE_ENABLE_NAVIGATION_UNREAD_COUNTS`, which defaults to false in every
  environment. A frontend build can opt back in by setting it to `true`.
- Keep unified unread dots on the existing
  `notificationInboxUnreadUpdates` subscription so the flag changes only
  the numeric badges. Legacy navigation keeps its presence dots.

Created with GPT-6.2 Sol in Codex.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/components/app/use-navigation-unread.test.tsx`

## Prior art

_not recorded_
