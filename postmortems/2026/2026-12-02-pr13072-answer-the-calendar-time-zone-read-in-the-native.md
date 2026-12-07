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
source: enriched
---

# fix(desktop): answer the calendar time zone read in the native E2E fixture

[#13072](https://github.com/macro-inc/macro/pull/13072), merged 2026-12-02.

## Symptom

Native Linux UI tests failed during startup because the fixture rejected the calendar time-zone request.

## Root cause

The strict fixture server had no handler for `GET /calendar/time-zone`, which the app now calls at startup.

## Fix

Add the no-saved-zone lookup response and retain the subsequent device-zone write in `apps/web/tests/native/fixtures/server.ts`. Permit the write method in CORS.

## How it was found

The native smoke and full test runs reproduced the missing handler.

## Prevention

Added read and quiet prefill coverage in `apps/web/tests/native/fixtures/server.test.ts`.

## Prior art

None found.
