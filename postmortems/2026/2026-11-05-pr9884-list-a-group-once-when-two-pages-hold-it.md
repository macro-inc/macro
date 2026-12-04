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
source: enriched
---

# fix(notifications-inbox): list a group once when two pages hold it

[#9884](https://github.com/macro-inc/macro/pull/9884), merged 2026-11-05.

## Symptom

The Notifications view could hit its error boundary with a duplicate list key.

## Root cause

Pages refetched separately, so a group moving between pages could be present twice. `orderInboxRows` flattened both copies.

## Fix

Deduplicate by group ID before ordering and flattening the rows. Keep the copy with the later `sortAt` in `notification-inbox-groups.ts`.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/notifications-inbox/queries/notification-inbox-groups.test.ts` checks a group present in two refetched pages.

## Prior art

None found.
