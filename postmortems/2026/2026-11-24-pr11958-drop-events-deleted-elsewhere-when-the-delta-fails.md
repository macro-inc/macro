---
pr: 11958
title: "fix(calendar): drop events deleted elsewhere when the delta fails"
date: 2026-11-24
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/features/meetings/queries/upcoming-calendar-events.test.ts"
  - "apps/web/src/lib/queries/calendar/graphql/range.ts"
  - "apps/web/src/lib/queries/calendar/graphql/sync-controller.ts"
  - "apps/web/src/lib/queries/calendar/graphql/tests/fake-calendar-cache.ts"
  - "apps/web/src/lib/queries/calendar/graphql/tests/invalidation.test.ts"
  - "apps/web/src/lib/queries/calendar/graphql/tests/sync-controller.test.ts"
  - "apps/web/src/lib/queries/calendar/graphql/viewport.ts"
  - "apps/web/src/lib/queries/calendar/occurrences.ts"
  - "apps/web/src/lib/queries/calendar/tests/cache-fallback.test.tsx"
  - "apps/web/src/lib/queries/calendar/tests/mutations.test.tsx"
  - "docs/agent-guide/calendar.md"
severity: user-facing
source: backfilled
---

# fix(calendar): drop events deleted elsewhere when the delta fails

[#11958](https://github.com/macro-inc/macro/pull/11958), merged 2026-11-24.

## Symptom

_not recorded_

## Root cause

When a guest cancelled a booking, the host's calendar kept showing it (in Upcoming events, and in the grid when the day was on screen) until a reload, although the event was already deleted on the server and its change-log entry and `refresh_calendar` poke had gone out.

A poke only reached the screen through the `CalendarChanges` delta it ran:

- If the delta failed (a network error, another tab handing over the local cache), the viewports reread a cache that still held the deleted event. The sync controller counted that cache as current, because only a REST answer counted as proof that the server had moved past it. After the delta's three retries, nothing tried again until the next poke.
- If the delta was held (a cache waiting for another tab to hand over its database can hold an operation for minutes), `invalidateCalendarOccurrences` waited on it and never refetched the viewports. Those not on screen also stayed fresh, so opening Calendar later showed the old list.

The gap applies to any change made in another browser, not only bookings, and to the grid as much as to Upcoming events, which reads the same occurrence viewports. On dev, while a host tab's deltas were failing on network errors, a booking made from the public booking page never reached that tab's grid or Upcoming events, although both of its pokes arrived.

## Fix

A change notice (a poke, or a calendar write settling) now counts the way a REST answer already did: until a delta that read the server after it completes, a read brings the cache forward first and reads REST if it can't.

```
poke ─▶ noticeChange() ─▶ runDelta() ── done, or 3 s pass ──▶ refetch viewports
                                                                    │
                       read: caught up? ── yes ─▶ answer from the cache
                                         └─ no ─▶ wait for the delta (read deadline)
                                                  └─ failed / still running ─▶ REST
```

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/meetings/queries/upcoming-calendar-events.test.ts`
- `apps/web/src/lib/queries/calendar/graphql/tests/fake-calendar-cache.ts`
- `apps/web/src/lib/queries/calendar/graphql/tests/invalidation.test.ts`
- `apps/web/src/lib/queries/calendar/graphql/tests/sync-controller.test.ts`
- `apps/web/src/lib/queries/calendar/tests/cache-fallback.test.tsx`
- `apps/web/src/lib/queries/calendar/tests/mutations.test.tsx`

## Prior art

_not recorded_
