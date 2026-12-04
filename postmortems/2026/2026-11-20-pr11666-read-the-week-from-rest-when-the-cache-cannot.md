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
source: enriched
---

# fix(calendar): read the week from REST when the cache cannot answer

[#11666](https://github.com/macro-inc/macro/pull/11666), merged 2026-11-20.

## Symptom

With several tabs open, Calendar could load for minutes and then show Calendar unavailable. Retry could repeat the failure.

## Root cause

After an initial cache success, calendar queries depended solely on `host.calendarRange`. A stalled or blocked owner handoff or a pending cache acknowledgement could prevent a viewport read from completing.

## Fix

`graphql/viewport.ts` gives the cache a bounded head start and uses REST when it stalls or cannot answer. `occurrences.ts` uses that viewport reader, so the fallback remains available after startup.

## How it was found

Production telemetry showed both owner-handoff-blocked errors and cache read timeouts.

## Prevention

`apps/web/src/lib/queries/calendar/graphql/tests/viewport.test.ts` and `apps/web/src/lib/queries/calendar/tests/cache-fallback.test.tsx` cover the viewport fallback.

## Prior art

- [#7734](https://github.com/macro-inc/macro/pull/7734): Introduced a fallback for a cache that had yet to answer its first calendar read.
