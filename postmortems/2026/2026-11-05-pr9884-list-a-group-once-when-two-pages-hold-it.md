---
pr: 9884
title: "fix(notifications-inbox): list a group once when two pages hold it"
date: 2026-11-05
area: "notifications-inbox"
crates:
  - "web"
paths:
  - "apps/web/src/features/notifications-inbox/queries/notification-inbox-groups.test.ts"
  - "apps/web/src/features/notifications-inbox/queries/notification-inbox-groups.ts"
severity: user-facing
source: backfilled
---

# fix(notifications-inbox): list a group once when two pages hold it

[#9884](https://github.com/macro-inc/macro/pull/9884), merged 2026-11-05.

## Symptom

_not recorded_

## Root cause

The Notifications view could crash into its error boundary with a duplicate list key (seen with a pull request row's id). The inbox's pages are refetched one at a time, so a group that moves between pages while that happens can sit on two of them, and `orderInboxRows` passed both copies' rows to the list. Live patches already move a group out of every page before placing it, so this needs a refetch racing a move.

## Fix

- `orderInboxRows` keeps each group's newest copy (the later `sortAt`) before flattening its rows, so the list gets each row id once.
- A regression test with a group caught on two pages.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/notifications-inbox/queries/notification-inbox-groups.test.ts`

## Prior art

_not recorded_
