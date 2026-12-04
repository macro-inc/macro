---
pr: 801
title: "fix(notifications): fix reconcile in notification source"
date: 2026-01-06
area: "notifications"
crates: []
paths:
  - "js/app/packages/notifications/notification-source.ts"
severity: user-facing
source: enriched
---

# fix(notifications): fix reconcile in notification source

[#801](https://github.com/macro-inc/macro/pull/801), merged 2026-01-06.

## Symptom

A notification could stay visible after an optimistic removal, when it was the last one for its entity.

## Root cause

In `notifications/notification-source.ts`, `createNotificationSource` reconciled groups present in the incoming map and left stored groups that had disappeared.

## Fix

Compare the stored entity keys to the incoming keys during reconciliation. Reconcile missing groups with an empty list keyed by `NOTIFICATION_KEY` so their notifications are cleared.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
