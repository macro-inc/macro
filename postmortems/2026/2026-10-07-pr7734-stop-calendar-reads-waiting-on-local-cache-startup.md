---
pr: 7734
title: "fix(calendar): stop calendar reads waiting on local cache startup"
date: 2026-10-07
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/lib/queries/calendar/calendars.ts"
  - "apps/web/src/lib/queries/calendar/graphql/flag.ts"
  - "apps/web/src/lib/queries/calendar/graphql/range.ts"
  - "apps/web/src/lib/queries/calendar/graphql/readiness.ts"
  - "apps/web/src/lib/queries/calendar/graphql/sync-controller.ts"
  - "apps/web/src/lib/queries/calendar/graphql/tests/invalidation.test.ts"
  - "apps/web/src/lib/queries/calendar/graphql/tests/range.test.ts"
  - "apps/web/src/lib/queries/calendar/graphql/tests/readiness.test.ts"
  - "apps/web/src/lib/queries/calendar/mutations.ts"
  - "apps/web/src/lib/queries/calendar/occurrences.ts"
  - "docs/AGENT_GUIDE/surfaces.md"
severity: user-facing
source: enriched
---

# fix(calendar): stop calendar reads waiting on local cache startup

[#7734](https://github.com/macro-inc/macro/pull/7734), merged 2026-10-07.

## Symptom

Calendar day and Upcoming surfaces could show loading placeholders for minutes if the local cache failed to start.

## Root cause

The calendar query waited for a cache host response while the worker queued reads until registration completed.

## Fix

Track readiness per host in `calendar/graphql/readiness.ts` and give an unanswered host one second before falling back to REST. Share pending first reads and route mutations through REST until a host has answered.

## How it was found

Cache host readiness spans and a development startup failure showed registration could block the calendar for minutes.

## Prevention

`calendar/graphql/tests/readiness.test.ts`, `range.test.ts`, and `invalidation.test.ts` cover the readiness timeout, range fallback, and cache invalidation behavior.

## Prior art

- [#7688](https://github.com/macro-inc/macro/pull/7688): Made the calendar viewport await the initial cached range response.
