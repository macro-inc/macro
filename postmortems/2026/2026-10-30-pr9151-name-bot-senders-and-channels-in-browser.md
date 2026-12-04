---
pr: 9151
title: "fix(notifications): name bot senders and channels in browser notifications"
date: 2026-10-30
area: "notifications"
crates:
  - "web"
paths:
  - "apps/web/src/features/notifications/notification-metadata.ts"
  - "apps/web/src/features/notifications/notification-platform.ts"
  - "apps/web/src/features/notifications/tests/notification-platform.test.ts"
severity: user-facing
source: backfilled
---

# fix(notifications): name bot senders and channels in browser notifications

[#9151](https://github.com/macro-inc/macro/pull/9151), merged 2026-10-30.

## Symptom

_not recorded_

## Root cause

A bot's channel reply produced a browser notification titled "Someone <Something>". Bot messages carry no user sender, and channel notifications ignored the sender and channel names the server already sends in their metadata.

## Fix

- Read `senderDisplayName` from any notification metadata as the actor, so bot messages are named after the bot.
- Take the channel name from channel notification metadata (`channelName`) instead of resolving it separately.
- Leave an unresolved target out of the title rather than showing a "Something" placeholder.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/notifications/tests/notification-platform.test.ts`

## Prior art

_not recorded_
