---
pr: 12465
title: "fix(desktop): answer the calendar delta read in the native E2E fixture"
date: 2026-11-30
area: "desktop"
crates:
  - "web"
paths:
  - "apps/web/tests/native/fixtures/server.test.ts"
  - "apps/web/tests/native/fixtures/server.ts"
severity: internal
source: backfilled
---

# fix(desktop): answer the calendar delta read in the native E2E fixture

[#12465](https://github.com/macro-inc/macro/pull/12465), merged 2026-11-30.

## Symptom

_not recorded_

## Root cause

Fixes Desktop Factory issue df-57: Linux E2E full fails: fixture server has no GraphqlUser.calendarChanges for the app's CalendarChanges query

## Fix

The calendar sync controller sends `CalendarChanges` with `since: []` by design once a calendar page has stored an empty watermark (rows cached while no calendar is linked), but the native fixture server did not resolve `GraphqlUser.calendarChanges`. The fixture now answers with an empty change set, an empty watermark and no reset, and a fixture test covers that read.

## How it was found

_not recorded_

## Prevention

- **Run after the fix (passes):** `/home/eric/state/factories/desktop-factory/log/fixes/df-57-calchanges/evidence/after-full.log` (build plus `bun run native:e2e` on this branch: every full-suite check passes, including the no-errored-request assertion; the one `CalendarChanges` request, `since: []`, is answered without error; artifacts in `evidence/after-full-artifacts/`)
- **Checks:** `just check`; `bun test tests/native/fixtures/server.test.ts` (the new calendar delta test passes; the one other failure, "matrix fixtures validate against the production backfill selections" on `autoJoinTeam`, fails the same way on unchanged main and is unrelated)

## Prior art

_not recorded_
