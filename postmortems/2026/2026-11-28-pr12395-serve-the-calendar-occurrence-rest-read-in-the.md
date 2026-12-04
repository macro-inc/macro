---
pr: 12395
title: "fix(desktop): serve the calendar occurrence REST read in the native E2E fixture"
date: 2026-11-28
area: "desktop"
crates:
  - "web"
paths:
  - "apps/web/tests/native/README.md"
  - "apps/web/tests/native/fixtures/bootstrap.ts"
  - "apps/web/tests/native/fixtures/server.test.ts"
severity: internal
source: backfilled
---

# fix(desktop): serve the calendar occurrence REST read in the native E2E fixture

[#12395](https://github.com/macro-inc/macro/pull/12395), merged 2026-11-28.

## Symptom

_not recorded_

## Root cause

Fixes Desktop Factory issue df-50: Linux E2E smoke and full fail: fixture server has no GraphqlUser.tagSets / propertyDefinitions nor GET /dss/calendar-events

## Fix

The property-catalog GraphQL fields were already added to the fixture on main (#12393), but the fixture still answered the calendar occurrence REST read (`GET /dss/calendar-events`, which the app uses when the calendar cache misses its 3 s read deadline) with "Unimplemented fixture", so the end-of-backfill check fails whenever that fallback fires. This serves it as an empty, ready occurrence page, with a fixture test and a README note.

## How it was found

_not recorded_

## Prevention

- **Run after the fix (passes):** `/home/eric/state/factories/desktop-factory/log/fixes/e2e-property-catalog/evidence/after-{smoke,full,links,notifications}.log`: all four suites pass, including the Calendar header checks (`PASS: Calendar header fits 440px to 320px windows`) and, in full, the offline filter checks; `after-fixtures.log` shows the new calendar occurrence test passing.
- **Checks:** `just check`, `bun test tests/native/fixtures` (51 pass; the one failure, `matrix fixtures validate against the production backfill selections`, is matrix-only and already fails on main: `GraphqlSoupChannel.autoJoinTeam` is null in the matrix corpus), `native:e2e:smoke`, `native:e2e`, `native:e2e:links`, `native:e2e:notifications`. `native:e2e:check` fails on main in `src/lib/core/constant/developmentProxy.ts`, which this change doesn't touch.

## Prior art

_not recorded_
