---
pr: 9626
title: "fix(home): show new notification rows live in notified_at lists"
date: 2026-11-05
area: "home"
crates:
  - "web"
paths:
  - "apps/web/src/lib/queries/notification/notification-soup.ts"
  - "apps/web/src/lib/queries/notification/tests/user-notifications.test.tsx"
  - "apps/web/src/lib/queries/soup/normalized-cache/operations.test.ts"
  - "apps/web/src/lib/queries/soup/normalized-cache/operations.ts"
severity: user-facing
source: enriched
---

# fix(home): show new notification rows live in notified_at lists

[#9626](https://github.com/macro-inc/macro/pull/9626), merged 2026-11-05.

## Symptom

On phones, a newly notified conversation was missing from Home's Signal list until another read occurred.

## Root cause

With GraphQL Soup active, `refetchSoupEntity` skipped uncached entities. The phone's `notified_at` list still used REST and needed a new read for those items.

## Fix

Pass a notification marker from `notification-soup.ts` and selectively invalidate mounted notification-ordered lists for new rows. Preserve the ordinary cache-miss behavior.

## How it was found

_not recorded_

## Prevention

`normalized-cache/operations.test.ts` and `notification/tests/user-notifications.test.tsx` cover the targeted refresh and notification call sites.

## Prior art

- [#6891](https://github.com/macro-inc/macro/pull/6891): Added the guard that prevented broad list-refresh storms.
