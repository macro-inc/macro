---
pr: 7139
title: "fix(channels): channel clicks not going to unread notification"
date: 2026-09-28
area: "channels"
crates:
  - "web"
paths:
  - "apps/web/src/features/agents-view/views/NewChatPage.test.tsx"
  - "apps/web/src/features/next-soup/utils.test.ts"
  - "apps/web/src/lib/queries/channel/notification-selection.test.ts"
  - "apps/web/src/lib/queries/channel/notification-selection.ts"
severity: user-facing
source: enriched
---

# fix(channels): channel clicks not going to unread notification

[#7139](https://github.com/macro-inc/macro/pull/7139), merged 2026-09-28.

## Symptom

Clicking a channel row could miss a newly arrived unread message.

## Root cause

`hydrateChannelNotificationSelection` skipped fetching when a bounded notification projection looked empty, even though that projection could be stale.

## Fix

`notification-selection.ts` refreshes bounded projections before choosing the target, including empty ones. Legacy rows without that projection continue using their existing notification source.

## How it was found

_not recorded_

## Prevention

`apps/web/src/lib/queries/channel/notification-selection.test.ts` checks empty and legacy projections. `apps/web/src/features/next-soup/utils.test.ts` verifies click targeting after a new arrival.

## Prior art

- [#6947](https://github.com/macro-inc/macro/pull/6947): Introduced channel navigation to the most recent unread notification.
