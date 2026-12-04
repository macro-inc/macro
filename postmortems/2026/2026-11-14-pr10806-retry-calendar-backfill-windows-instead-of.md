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
source: backfilled
---

# fix(desktop): retry calendar backfill windows instead of stopping the lane

[#10806](https://github.com/macro-inc/macro/pull/10806), merged 2026-11-14.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

`runCalendarBackfill` awaited each gap window with no error handling, so one native cache hydration rejected with "superseded by a foreground write" ended the whole backfill and left the remaining months unfetched until reload. Each window is now retried with backoff (respecting the abort signal), and a window that keeps failing is skipped so the remaining months still fill.

Fixes https://github.com/macro-inc/macro/issues/10805

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/queries/calendar/graphql/tests/backfill.test.ts`

## Prior art

_not recorded_
