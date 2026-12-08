---
pr: 8407
title: "fix(notifications): stop re-requesting a failed notification page"
date: 2026-10-22
area: "notifications"
crates:
  - "web"
paths:
  - "apps/web/src/features/notifications/notification-source.ts"
  - "apps/web/src/features/notifications/tests/notification-source-pagination.test.tsx"
severity: user-facing
source: enriched
---

# fix(notifications): stop re-requesting a failed notification page

[#8407](https://github.com/macro-inc/macro/pull/8407), merged 2026-10-22.

## Symptom

An expired session could repeatedly request the same notification page and receive HTTP 401.

## Root cause

The eager-pagination effect in `notification-source.ts` requested another page whenever a cursor remained and fetching stopped, including after a fetch error.

## Fix

Return early from the effect when `notificationsQuery.error` is set. The query can still recover through its normal refetch behavior.

## How it was found

Trace aggregation found one browser tab repeatedly requesting the same cursor after authentication expired.

## Prevention

Add `features/notifications/tests/notification-source-pagination.test.tsx` to cover the failed page path.

## Prior art

None found.
