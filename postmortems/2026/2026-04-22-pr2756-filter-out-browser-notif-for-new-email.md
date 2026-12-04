---
pr: 2756
title: "fix(notif): filter out browser notif for new email"
date: 2026-04-22
area: "notif"
crates: []
paths:
  - "js/app/packages/notifications/notification-platform.ts"
severity: user-facing
source: enriched
---

# fix(notif): filter out browser notif for new email

[#2756](https://github.com/macro-inc/macro/pull/2756), merged 2026-04-22.

## Symptom

New-email events emitted browser notifications.

## Root cause

`maybeHandlePlatformNotification` in `notification-platform.ts` excluded document mentions but continued handling `new_email`.

## Fix

Add `new_email` to the early filter. Those events no longer proceed through platform notification handling.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#1620](https://github.com/macro-inc/macro/pull/1620): It added the same platform filter for document mentions.
