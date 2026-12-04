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
source: backfilled
---

# fix(calendar): sync once when Calendar opens on an event it doesn't have yet

[#8712](https://github.com/macro-inc/macro/pull/8712), merged 2026-10-24.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Adding a shared event and pressing Open right away (or tapping its mention) opened Calendar without the copy's details: the copy runs a delta only when a calendar is already reading the cache, so a tab that hadn't shown Calendar resolved the open target against a cached week without the copy, and the target never reached the grid. Calendar resolves an open target through a locator query over the target's range; when that query answers without the event, `createCalendarFocusTarget` (shared by the calendar view and the calendar block) now runs one delta sync (waiting for a cache that is still starting) and refetch for that request, so the event arrives before the request expires. This also covers other opens of events the tab hasn't synced yet; the refresh happens at most once per open and is traced as `calendar.focus_target_refresh`.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/calendar-view/calendar-target.test.ts`
- `apps/web/src/lib/queries/calendar/graphql/tests/invalidation.test.ts`

## Prior art

_not recorded_
