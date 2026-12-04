---
pr: 13072
title: "fix(desktop): answer the calendar time zone read in the native E2E fixture"
date: 2026-12-02
area: "desktop"
crates:
  - "web"
paths:
  - "apps/web/tests/native/fixtures/server.test.ts"
  - "apps/web/tests/native/fixtures/server.ts"
severity: internal
source: backfilled
---

# fix(desktop): answer the calendar time zone read in the native E2E fixture

[#13072](https://github.com/macro-inc/macro/pull/13072), merged 2026-12-02.

## Symptom

_not recorded_

## Root cause

Fixes Desktop Factory issue df-62: Linux E2E smoke and full fail: fixture server has no GET /calendar/time-zone

## Fix

The app now reads the person's time zone at startup, which the strict native E2E fixture rejected as unimplemented. The fixture now answers GET /calendar/time-zone as the server does for a person with no saved zone and no primary calendar, and keeps the PUT the app then sends to store the device's zone (CORS allows PUT).

## How it was found

_not recorded_

## Prevention

- **Run after the fix (passes):** `~/state/factories/desktop-factory/log/queue/20261202-081634-f498/{smoke,full}/output.log` (this branch, de472a3ba8): GET and PUT /calendar/time-zone are answered with no fixture errors, the `runner.ts:237` check passes, and both suites go on to pass the Email, Tasks, Drive and Companies header steps. Both then stop at a later step the nightly never reached: the Calendar header at 440px cuts off Choose month. That is a separate regression from Calendar header changes in the same window, not from this fixture, and needs its own issue.
- **Checks:** `just check`, `bun run native:e2e:fixtures` (the new case passes; the one failure, `matrix fixtures validate against the production backfill selections`, fails identically on main), `tsc` on `tests/native/tsconfig.json` and `tsconfig.browser.json`

## Prior art

_not recorded_
