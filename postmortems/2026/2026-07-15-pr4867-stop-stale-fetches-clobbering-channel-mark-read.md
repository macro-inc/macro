---
pr: 4867
title: "fix(notifications): stop stale fetches clobbering channel mark-read"
date: 2026-07-15
area: "notifications"
crates:
  - "web"
paths:
  - "apps/web/src/features/notifications/components/MarkMessageNotifications.tsx"
  - "apps/web/src/features/notifications/notification-helpers.ts"
  - "apps/web/src/features/notifications/notification-source.ts"
  - "apps/web/src/lib/queries/notification/user-notifications.ts"
severity: user-facing
source: backfilled
---

# fix(notifications): stop stale fetches clobbering channel mark-read

[#4867](https://github.com/macro-inc/macro/pull/4867), merged 2026-07-15.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Fixes the stuck unread widget by enforcing invariants at merge time instead of suppressing fetches. Seen is monotone (no unsee API), so a `seenOverrides` map (twin of the existing `doneOverrides`) overlays client-asserted `viewed_at` over whatever the cache says — a stale refetch snapshot or a `fetchNextPage` append committing pre-write pages can land freely without regressing unread surfaces, and overrides retire once the cache confirms seen at a quiet moment. Unconfirmed websocket inserts are re-prepended after fetch commits so a snapshot that predates them can't silently drop the row. With both invariants in place, all fetch cancellation around mark mutations is removed: refetches always run to completion, so marking never costs freshness. Also un-latches `MarkMessageNotifications` (signal-gated bounded retry), gates unread surfaces on data presence instead of `isSuccess`, and skips empty bulk marks.

Verified in dev against real races: a throttled mark racing a full 16-page refetch (refetch completes, widget never regresses, second refetch converges and prunes), a synthetic WS insert mid-refetch surviving two commits, a mark fired when 1/16 crawl pages had loaded with the crawl finishing uninterrupted, mark-API failure rolling back truthfully with bounded retries, and two-tab convergence through server truth.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
