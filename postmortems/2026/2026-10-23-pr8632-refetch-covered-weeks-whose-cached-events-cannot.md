---
pr: 8632
title: "fix(calendar): refetch covered weeks whose cached events cannot be read"
date: 2026-10-23
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/lib/queries/calendar/graphql/range.ts"
  - "apps/web/src/lib/queries/calendar/graphql/tests/range.test.ts"
  - "docs/agent-guide/calendar.md"
severity: user-facing
source: backfilled
---

# fix(calendar): refetch covered weeks whose cached events cannot be read

[#8632](https://github.com/macro-inc/macro/pull/8632), merged 2026-10-23.

## Symptom

_not recorded_

## Root cause

On dev, "Projects discussion", a one-off event Gab organizes, was missing from his calendar in one browser, while the recurring events of the same week showed. The server returns the event over REST and GraphQL, and a browser with a cold cache renders it. The browser's local calendar cache was dropping it.

Normalized cache records survive deploys when the schema change is compatible (#5275), and #8607 and #8578 added `isSnapshot` and `viewerCan.organize` to `CalendarEventFields`. A record written by an older bundle lacks those fields, so `readRecordsByKeys` reports it as a miss. `readCalendarRange` dropped such occurrences silently while the week still counted as covered, so nothing ever refetched it. Recurring events recover whenever any later page rewrites their event record; a one-off event in an already covered week stays hidden.

Reproduced on dev in an isolated browser context: occurrences cached without those two fields make every covered week render empty from the cache, with no request. With this change, the same cache refetches each week once and renders it, including the event above.

## Fix

```
calendarRange(viewport) -> covered keys
readRecordsByKeys(keys) -> items + unreadable keys
  unreadable keys this host has not refetched yet?
    yes -> fetch the viewport window (the gap-fetch path: coverage merge,
           watermark lowered) -> calendarRange -> read again
           a failed fetch answers with what was readable, as offline,
           and releases the keys so a later read retries
    no  -> answer with the readable items
```

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/queries/calendar/graphql/tests/range.test.ts`

## Prior art

_not recorded_
