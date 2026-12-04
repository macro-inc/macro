---
pr: 3949
title: "fix(email): pasted email mentions no longer show as deleted after a new-email notification"
date: 2026-06-10
area: "email"
crates: []
paths:
  - "js/app/packages/notifications/notification-resolvers.ts"
  - "js/app/packages/notifications/tests/notification-resolvers.test.ts"
  - "js/app/packages/queries/preview/dataloader.ts"
  - "js/app/packages/queries/preview/tests/dataloader.test.ts"
  - "js/app/packages/service-clients/service-storage/client.ts"
severity: user-facing
source: backfilled
---

# fix(email): pasted email mentions no longer show as deleted after a new-email notification

[#3949](https://github.com/macro-inc/macro/pull/3949), merged 2026-06-10.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Notification resolvers requested previews with entity type `email_thread`, which no preview fetcher handles, so the dataloader cached `does_not_exist` under the id-keyed preview query for 24h and pasting the email's URL rendered the mention as Deleted. Maps EntityType to ItemType before fetching, skips unroutable types, and falls back to `no_access` for ids missing from a batch result so only fetcher responses can report deletion.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `js/app/packages/notifications/tests/notification-resolvers.test.ts`
- `js/app/packages/queries/preview/tests/dataloader.test.ts`

## Prior art

_not recorded_
