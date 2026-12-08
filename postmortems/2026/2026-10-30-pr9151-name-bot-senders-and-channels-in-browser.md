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
source: enriched
---

# fix(notifications): name bot senders and channels in browser notifications

[#9151](https://github.com/macro-inc/macro/pull/9151), merged 2026-10-30.

## Symptom

A browser notification for a bot's channel reply could show generic placeholders for
both the sender and channel.

## Root cause

The platform notification composer depended on a human sender or separate target lookup
and ignored the sender and channel names already in channel metadata.

## Fix

`apps/web/src/features/notifications/notification-platform.ts` uses `senderDisplayName`
for the actor. `notification-metadata.ts` exposes the channel name from metadata, and
the title omits an unresolved target.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/notifications/tests/notification-platform.test.ts` covers a named
bot reply and a notification with an unnamed target.

## Prior art

None found.
