---
pr: 8712
title: "fix(calendar): sync once when Calendar opens on an event it doesn't have yet"
date: 2026-10-24
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-calendar/CalendarBlockAdapter.tsx"
  - "apps/web/src/features/calendar-view/calendar-target.test.ts"
  - "apps/web/src/features/calendar-view/calendar-target.ts"
  - "apps/web/src/features/calendar-view/calendar-view.tsx"
  - "apps/web/src/lib/queries/calendar/graphql/tests/invalidation.test.ts"
  - "apps/web/src/lib/queries/calendar/occurrences.ts"
  - "docs/agent-guide/calendar.md"
severity: user-facing
source: enriched
---

# fix(calendar): sync once when Calendar opens on an event it doesn't have yet

[#8712](https://github.com/macro-inc/macro/pull/8712), merged 2026-10-24.

## Symptom

Opening a newly shared event could show Calendar without opening its details.

## Root cause

A cold tab resolved the target against a cached week without the event, and delta sync only ran while a calendar was already reading the cache.

## Fix

`createCalendarFocusTarget` retries a locator miss after one delta sync, waiting for a starting cache if needed. The block and Calendar view share this resolution logic.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/calendar-view/calendar-target.test.ts` covers target refresh. `apps/web/src/lib/queries/calendar/graphql/tests/invalidation.test.ts` covers the query invalidation.

## Prior art

None found.
