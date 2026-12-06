---
pr: 0
title: "fix(calendar): keep the background backfill inside the served range after midnight"
date: 2026-12-06
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/lib/queries/calendar/graphql/backfill.ts"
  - "apps/web/src/lib/queries/calendar/graphql/tests/backfill.test.ts"
severity: internal
source: written
---

# fix(calendar): keep the background backfill inside the served range after midnight

[#0](https://github.com/macro-inc/macro/pull/0), merged YYYY-MM-DD.

## Symptom

In production, `CalendarOccurrences` returned `BAD_USER_INPUT` ("calendar range must be positive, at most 370 days, and inside the maintained one-year-history/two-year-future window"). Each episode was three requests, 2 s and then 4 s apart, from tabs that were not on a calendar screen. Nobody saw an error. The oldest backfill month stayed unfilled until the next run.

## Root cause

The calendar cache's background backfill (`runCalendarBackfill`) worked out its months once, when it started. It clamped the oldest month to start at local midnight 364 days back. The server accepts nothing earlier than 365 days before its own clock. A run that was still going after the next local midnight still sent the start it had planned. That could be a long run, or a tab or laptop that slept mid-run. By then that start was more than 365 days back, so all three attempts at the window were refused. One run started at 23:59:59 local and reached the oldest month 22 seconds after midnight.

## Fix

Each month is clipped to the served range when its turn comes, using the current time rather than the start time. Each window attempt also checks the served range first and skips a window that midnight has moved past. The next run fetches that window instead. The backfill takes a clock (`now: () => Date`) in place of a fixed start date.

## How it was found

The GraphQL calendar rollout health check counted the new `BAD_USER_INPUT` errors. The server spans and the web transport spans in the same traces showed the backfill's retry rhythm and page size, and the browsers' time zones put two episodes seconds after local midnight.

## Prevention

`backfill.test.ts` runs a backfill that starts at 23:59:59 and crosses midnight, once before the oldest month is read and once between the read and the fetch. Every request it sends must pass the server's history bound at the moment it is sent. Both cases fail without the fix.

## Prior art

None found for a client range drifting past the server's rolling window. Related: #13776 (the out-of-range banner on phones), #12523 (the not-ready policy in the same range module).
