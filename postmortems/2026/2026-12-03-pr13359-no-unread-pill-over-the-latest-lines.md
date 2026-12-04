---
pr: 13359
title: "fix(channel): no unread pill over the latest lines"
date: 2026-12-03
area: "channel"
crates:
  - "web"
paths:
  - "apps/web/src/features/channel/Channel/Channel.tsx"
  - "apps/web/src/features/channel/Channel/UnreadNotificationsOverlay.tsx"
  - "apps/web/src/features/channel/Channel/create-channel-unread-navigation.ts"
  - "apps/web/src/features/channel/Channel/tests/create-channel-unread-navigation.test.tsx"
  - "apps/web/src/features/channel/Channel/tests/unread-thread-navigation.test.ts"
  - "apps/web/src/features/channel/Channel/unread-thread-navigation.ts"
severity: user-facing
source: backfilled
---

# fix(channel): no unread pill over the latest lines

[#13359](https://github.com/macro-inc/macro/pull/13359), merged 2026-12-03.

## Symptom

_not recorded_

## Root cause

In a DM scrolled to the bottom, the channel's **Unread notification** pill (`UnreadNotificationsOverlay`, the channel's own unread navigation, not the teammate notifications) floated over the last message, just above the composer. A thread disclosure counts as below once its bottom edge passes the composer's edge, so one sitting a pixel past it at the very bottom made the pill point down at nothing, over the conversation's last lines.

## Fix

- Scrolled to the latest with nothing newer to load, nothing is below: the pill never points down there (`unreadNotificationChip`, new `atLatest`, from the thread list's `isNearBottom` and the timeline having no newer page). Pointing up still works.
- While the pill points down, the thread list reserves its room at the end (`BELOW_PILL_RESERVE_PX` added to the list's end inset), so it sits below the last line instead of over it.

Tests: a unit case for `atLatest`; the unread navigation test now checks that a disclosure behind the composer shows no pill at the bottom and does once scrolled up.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/channel/Channel/tests/create-channel-unread-navigation.test.tsx`
- `apps/web/src/features/channel/Channel/tests/unread-thread-navigation.test.ts`

## Prior art

_not recorded_
