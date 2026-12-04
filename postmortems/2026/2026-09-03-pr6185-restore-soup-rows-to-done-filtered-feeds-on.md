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
source: backfilled
---

# fix(inbox): restore soup rows to done-filtered feeds on incoming notifications

[#6185](https://github.com/macro-inc/macro/pull/6185), merged 2026-09-03.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Marking a channel notification done removes the row from the inbox's done-filtered soup pages, but the entity stays in the normalized cache, so the next websocket notification took the field-merge path and could never re-add the row — new channel notifications stayed invisible until refresh (the sidebar still updated because its queries kept the row). Incoming notifications now re-insert the cached entity into the done-excluding queries it is missing from, which also covers rows whose feed was fetched while they had nothing outstanding.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/queries/notification/tests/user-notifications.test.tsx`
- `apps/web/src/lib/queries/soup/normalized-cache/operations.test.ts`

## Prior art

_not recorded_
