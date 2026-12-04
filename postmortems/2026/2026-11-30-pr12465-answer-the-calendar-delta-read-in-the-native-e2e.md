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
source: enriched
---

# fix(desktop): answer the calendar delta read in the native E2E fixture

[#12465](https://github.com/macro-inc/macro/pull/12465), merged 2026-11-30.

## Symptom

The full native Linux end-to-end run failed when the app requested a calendar delta with an empty watermark.

## Root cause

The fixture server did not resolve `GraphqlUser.calendarChanges`, which the calendar controller can request when no calendar is linked.

## Fix

`apps/web/tests/native/fixtures/server.ts` returns an empty delta and watermark without requesting a reset. This covers the no-linked-calendar fixture case.

## How it was found

The native nightly run recorded two failing CalendarChanges requests with an empty watermark.

## Prevention

`apps/web/tests/native/fixtures/server.test.ts` adds a calendar delta read test.

## Prior art

None found.
