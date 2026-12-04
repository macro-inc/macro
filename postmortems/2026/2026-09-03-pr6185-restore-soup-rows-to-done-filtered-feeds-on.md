---
pr: 6185
title: "fix(inbox): restore soup rows to done-filtered feeds on incoming notifications"
date: 2026-09-03
area: "inbox"
crates:
  - "web"
paths:
  - "apps/web/src/lib/queries/notification/tests/user-notifications.test.tsx"
  - "apps/web/src/lib/queries/notification/user-notifications.ts"
  - "apps/web/src/lib/queries/soup/normalized-cache/grouped-operations.ts"
  - "apps/web/src/lib/queries/soup/normalized-cache/index.ts"
  - "apps/web/src/lib/queries/soup/normalized-cache/operations.test.ts"
  - "apps/web/src/lib/queries/soup/normalized-cache/operations.ts"
severity: user-facing
source: enriched
---

# fix(inbox): restore soup rows to done-filtered feeds on incoming notifications

[#6185](https://github.com/macro-inc/macro/pull/6185), merged 2026-09-03.

## Symptom

A new channel notification could update the sidebar but stay absent from Inbox until refresh.

## Root cause

Marking the row done removed it from filtered pages but kept its entity in the normalized cache. The incoming notification merged cache fields without reinserting the row.

## Fix

`optimisticInsertNotification` calls `restoreSoupEntityToDoneFilteredQueries` for the cached entity. The cache operations restore missing rows to matching feeds and check continuation pages before inserting to avoid duplicates.

## How it was found

_not recorded_

## Prevention

`apps/web/src/lib/queries/notification/tests/user-notifications.test.tsx` covers restoration from an incoming notification. `apps/web/src/lib/queries/soup/normalized-cache/operations.test.ts` adds cache restoration cases.

## Prior art

None found.
