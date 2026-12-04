---
pr: 418
title: "fix: optimistically mark email thread as read"
date: 2025-12-02
area: "repo"
crates: []
paths:
  - "js/app/packages/macro-entity/src/components/UnifiedInfiniteList.tsx"
  - "js/app/packages/macro-entity/src/queries/email.ts"
  - "js/app/packages/notifications/components/DebouncedNotificationReadMarker.tsx"
severity: user-facing
source: enriched
---

# fix: optimistically mark email thread as read

[#418](https://github.com/macro-inc/macro/pull/418), merged 2025-12-02.

## Symptom

An inbox row could remain unread after the debounced email read marker ran.

## Root cause

`EmailDebouncedReadMarker` sent the seen request without updating the inbox query cache. `isNewerEntity` in `UnifiedInfiniteList.tsx` also rejected replacements with unchanged timestamps.

## Fix

Call `optimisticMarkEmailAsRead` from `DebouncedNotificationReadMarker.tsx` before the server request. The helper in `queries/email.ts` marks the matching cached inbox thread as read, and `isNewerEntity` now accepts equal timestamps so the list can display the update.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
