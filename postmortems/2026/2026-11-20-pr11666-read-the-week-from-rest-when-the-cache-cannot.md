---
pr: 11666
title: "fix(calendar): read the week from REST when the cache cannot answer"
date: 2026-11-20
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/lib/queries/calendar/graphql/readiness.ts"
  - "apps/web/src/lib/queries/calendar/graphql/tests/viewport.test.ts"
  - "apps/web/src/lib/queries/calendar/graphql/viewport.ts"
  - "apps/web/src/lib/queries/calendar/occurrences.ts"
  - "apps/web/src/lib/queries/calendar/tests/cache-fallback.test.tsx"
  - "docs/agent-guide/calendar.md"
severity: user-facing
source: backfilled
---

# fix(calendar): read the week from REST when the cache cannot answer

[#11666](https://github.com/macro-inc/macro/pull/11666), merged 2026-11-20.

## Symptom

_not recorded_

## Root cause

With several Macro tabs open, the calendar week could sit on its loading skeleton for minutes and then show "Calendar unavailable"; Retry did not help, and closing every tab cleared it.

Once the local cache has answered one calendar read in a tab, every later week reads only through it (`readCalendarRange` calls `host.calendarRange` directly). The only REST fallback was the one-second head start for a cache that has never answered. When another tab holds or is handing over the cache's database:

- the page pauses read timeouts while it waits for a new owner, so the range read never settles;
- a coverage commit and a fetched page's write acknowledgement have no deadline at all;
- a blocked owner handoff rejects every read with `owner-handoff-blocked`, which surfaced as the error overlay, and Retry went down the same path.

In production over the last day, 98 users logged the handoff-blocked rejection and 19 logged a cache read timeout.

## Fix

The calendar's own startup fallback is the precedent, now applied to every viewport read. This matches the urql cache exchange, which also sends a query to the network when its cache read fails.

```
viewport read (deadline 3 s; 1 s while another read of this host is overdue)
  ├─ cache path settles in time
  │    ├─ range ─────────────────────────────────────────► cache
  │    ├─ not-ready / unsupported ───────────────────────► REST     (as before)
  │    ├─ cache request throws (handoff refused, timeout) ► REST     (cache-error)
  │    └─ GraphQL fetch of a gap fails ──────────────────► REST     (fetch-error)
  └─ still running at the deadline ──► REST starts; first answer wins
       ├─ cache answers first ──► cache, REST aborted
       ├─ REST answers first ───► REST; cache path keeps running  (deadline / stalled)
       └─ REST fails ───────────► the cache gets one more deadline, else the error
```

The cache path is never cancelled at the deadline, so a merely slow read still commits its coverage and the next read of that week comes from the cache. While it is overdue, other viewports give the cache the startup head start (1 s) rather than the full deadline. Weeks it covers still render at once, and a wedged cache costs each later week one second instead of three.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/queries/calendar/graphql/tests/viewport.test.ts`
- `apps/web/src/lib/queries/calendar/tests/cache-fallback.test.tsx`

## Prior art

_not recorded_
