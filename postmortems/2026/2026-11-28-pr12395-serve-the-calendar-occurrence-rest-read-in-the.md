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
source: enriched
---

# fix(desktop): serve the calendar occurrence REST read in the native E2E fixture

[#12395](https://github.com/macro-inc/macro/pull/12395), merged 2026-11-28.

## Symptom

Native E2E runs could fail their backfill check when Calendar fell back to a REST occurrence read.

## Root cause

The fixture server had no `GET /dss/calendar-events` response for the cache-timeout fallback.

## Fix

Serve an empty ready page from `apps/web/tests/native/fixtures/bootstrap.ts`. This gives the test app a valid fallback response with no further pages.

## How it was found

Native E2E reported the calendar REST endpoint as unimplemented.

## Prevention

`apps/web/tests/native/fixtures/server.test.ts` checks the response and verifies that no fixture request error is recorded.

## Prior art

None found.
