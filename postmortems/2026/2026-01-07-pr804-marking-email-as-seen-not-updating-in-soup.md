---
pr: 804
title: "fix(email): Marking email as seen not updating in soup"
date: 2026-01-07
area: "email"
crates: []
paths:
  - "js/app/packages/notifications/components/DebouncedNotificationReadMarker.tsx"
severity: user-facing
source: enriched
---

# fix(email): Marking email as seen not updating in soup

[#804](https://github.com/macro-inc/macro/pull/804), merged 2026-01-07.

## Symptom

Marking an email as seen did not refresh its state in Soup.

## Root cause

In `DebouncedNotificationReadMarker.tsx`, `EmailDebouncedReadMarker` gated the mutation on a matching notification and did not invalidate DSS queries on success.

## Fix

Invoke the mutation from the debounced callback without the notification lookup. On success, invalidate queries whose key includes `dss` so Soup can fetch the new seen state.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#770](https://github.com/macro-inc/macro/pull/770): It changed the unread guard in the same debounced mark-seen flow.
- [#418](https://github.com/macro-inc/macro/pull/418): It addressed how the UI reflects the same mark-seen mutation.
