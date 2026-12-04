---
pr: 10806
title: "fix(desktop): retry calendar backfill windows instead of stopping the lane"
date: 2026-11-14
area: "desktop"
crates:
  - "web"
paths:
  - "apps/web/src/lib/queries/calendar/graphql/backfill.ts"
  - "apps/web/src/lib/queries/calendar/graphql/tests/backfill.test.ts"
severity: user-facing
source: enriched
---

# fix(desktop): retry calendar backfill windows instead of stopping the lane

[#10806](https://github.com/macro-inc/macro/pull/10806), merged 2026-11-14.

## Symptom

A superseded native cache hydration stopped calendar backfill and left later months unfetched until reload.

## Root cause

`runCalendarBackfill` awaited each window without handling a rejected fetch.

## Fix

Retry each window up to three times with abort-aware backoff in `backfill.ts`. Skip a window that still fails so the remaining months can load.

## How it was found

The PR body records a test reproduction using a hydration superseded by a foreground write.

## Prevention

`backfill.test.ts` checks retrying a superseded window and continuing after permanent window failure.

## Prior art

None found.
