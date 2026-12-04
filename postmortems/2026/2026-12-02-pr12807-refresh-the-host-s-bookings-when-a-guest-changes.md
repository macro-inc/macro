---
pr: 12807
title: "fix(scheduling): refresh the host's bookings when a guest changes one"
date: 2026-12-02
area: "scheduling"
crates:
  - "web"
paths:
  - "apps/web/src/features/scheduling/queries/calendar-sync.test.ts"
  - "apps/web/src/features/scheduling/queries/calendar-sync.ts"
  - "apps/web/src/features/scheduling/queries/source.test.ts"
  - "apps/web/src/features/scheduling/queries/source.ts"
  - "apps/web/src/lib/queries/sync/use-query-sync.ts"
  - "docs/agent-guide/calendar.md"
severity: user-facing
source: backfilled
---

# fix(scheduling): refresh the host's bookings when a guest changes one

[#12807](https://github.com/macro-inc/macro/pull/12807), merged 2026-12-02.

## Symptom

_not recorded_

## Root cause

A host with Scheduling → Bookings open never saw a guest's new booking, reschedule or cancellation; only a reload did. The bookings query had no live refresh: no subscription, no focus refetch, and the default 5-minute stale time.

## Fix

It follows the path the calendar already uses instead of adding a timer.
- **The signal:** every booking change writes the host's calendar event through the calendar mutation service, and that service already sends the inbox's viewers `refresh_calendar` `synced` for the link (`calendar_changed` → `calendar.refresh_inbox_viewers`). On dev that fan-out reaches the host for guest bookings, moves and cancels.
- **The handler:** the connection websocket's `refresh_calendar` branch in `use-query-sync.ts` now also calls `handleSchedulingCalendarRefresh` (new `features/scheduling/queries/calendar-sync.ts`). On `synced` it invalidates the bookings queries, so an open list refetches. Insights need nothing: each load already reads fresh. A connection websocket reconnect invalidates them too, as `use-query-sync` already does for its other socket-fed queries.
- **The settle window:** the booking's status is saved after its calendar write (`finish_operation`), so a refresh can still read the booking as `processing`. Recovery sets `processing` before its write too. The list therefore reads again while it holds a `processing` booking, the rule the guest's receipt already follows: every 2 s for the first 30 s, then once a minute. A booking still processing after that is stuck until recovery, whose calendar write refreshes the list again.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/scheduling/queries/calendar-sync.test.ts`
- `apps/web/src/features/scheduling/queries/source.test.ts`

## Prior art

_not recorded_
