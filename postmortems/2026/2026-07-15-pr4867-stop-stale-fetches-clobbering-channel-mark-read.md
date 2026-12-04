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
source: enriched
---

# fix(notifications): stop stale fetches clobbering channel mark-read

[#4867](https://github.com/macro-inc/macro/pull/4867), merged 2026-07-15.

## Symptom

The unread channel widget could stay unread after a message was marked read. A websocket notification could also disappear during a refetch.

## Root cause

A stale refetch or page append could overwrite optimistic `viewed_at` or omit an unconfirmed websocket insert. `MarkMessageNotifications` marked only once per mount.

## Fix

The notification merge path overlays client-seen timestamps until confirmed and preserves unconfirmed websocket rows across fetch commits. `MarkMessageNotifications.tsx` replaces its one-shot latch with bounded retry, and marking no longer cancels fetches.

## How it was found

Development checks exercised throttled marks and refetches, websocket inserts during a refetch, mark failures, and two-tab convergence.

## Prevention

No new regression test added.

## Prior art

None found.
