---
pr: 1946
title: "fix: email notifications not marked as read after opening email"
date: 2026-03-13
area: "repo"
crates: []
paths:
  - "js/app/packages/notifications/components/DebouncedNotificationReadMarker.tsx"
severity: user-facing
source: enriched
---

# fix: email notifications not marked as read after opening email

[#1946](https://github.com/macro-inc/macro/pull/1946), merged 2026-03-13.

## Symptom

Email thread notifications could remain unread after opening the thread.

## Root cause

`EmailDebouncedReadMarker` did not mark notifications for the associated `email_thread` entity.

## Fix

`DebouncedNotificationReadMarker.tsx` adds a call to `markNotificationsForEntityAsRead` using the source and thread ID. The debounce path now marks the thread's notifications read.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#1101](https://github.com/macro-inc/macro/pull/1101): Addressed the missing notification read update for channels.
