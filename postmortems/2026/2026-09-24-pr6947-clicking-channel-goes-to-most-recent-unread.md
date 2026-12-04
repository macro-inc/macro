---
pr: 6947
title: "fix: clicking channel goes to most recent unread notification"
date: 2026-09-24
area: "repo"
crates:
  - "web"
paths:
  - "apps/web/src/features/channels-view/components/rail/ChannelsRail.tsx"
  - "apps/web/src/features/next-soup/utils.test.ts"
  - "apps/web/src/features/next-soup/utils.ts"
  - "apps/web/src/lib/queries/channel/notification-selection.test.ts"
  - "apps/web/src/lib/queries/channel/notification-selection.ts"
  - "docs/AGENT_GUIDE/channels.md"
severity: user-facing
source: backfilled
---

# fix: clicking channel goes to most recent unread notification

[#6947](https://github.com/macro-inc/macro/pull/6947), merged 2026-09-24.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Clicking a conversation in the Chat sidebar opens its newest currently unread notification, including thread replies. Each click uses current unread state and falls back to the latest message when no unread notifications remain.

Selections use available notifications synchronously; channels that require notification hydration use a guarded async path. Home keeps its existing row-target behavior.

Validation: 73 focused tests passed, TypeScript and `just check` passed, and opening an unread channel was verified in the browser.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/next-soup/utils.test.ts`
- `apps/web/src/lib/queries/channel/notification-selection.test.ts`

## Prior art

_not recorded_
