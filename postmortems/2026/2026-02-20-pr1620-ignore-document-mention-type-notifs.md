---
pr: 1620
title: "fix(notifs): ignore document_mention type notifs"
date: 2026-02-20
area: "notifs"
crates: []
paths:
  - "js/app/packages/notifications/notification-platform.ts"
  - "js/app/packages/notifications/notification-stacking.ts"
severity: user-facing
source: enriched
---

# fix(notifs): ignore document_mention type notifs

[#1620](https://github.com/macro-inc/macro/pull/1620), merged 2026-02-20.

## Symptom

Document mentions could show up as browser notifications and appear within notification stacks.

## Root cause

`maybeHandlePlatformNotification` and `stackNotifications` included notifications tagged `document_mention` in their processing.

## Fix

`notification-platform.ts` returns early for `document_mention`. `notification-stacking.ts` removes those notifications before grouping the remaining entries.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
