---
pr: 11981
title: "fix(tasks): keep the due when picking a start time beside a no-time date"
date: 2026-11-24
area: "tasks"
crates:
  - "web"
paths:
  - "apps/web/src/features/property/utils/start-due.test.ts"
  - "apps/web/src/features/property/utils/start-due.ts"
severity: user-facing
source: backfilled
---

# fix(tasks): keep the due when picking a start time beside a no-time date

[#11981](https://github.com/macro-inc/macro/pull/11981), merged 2026-11-24.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

A start time picked from the dates picker's time list on a range where one end was saved without a time kept the length measured from that end's stored midnight or end of day, so the due date jumped: a whole-day start on Nov 24 with a due date of Nov 27 8:00 PM, and a start picked at 9:00 AM, sent the due date to Nov 28 5:00 AM; a 9:00 AM start beside a whole-day due date saved from a suggestion gave the due date a time the next morning. An end saved without a time now has no length to keep: the start time is set on its own and a whole-day due date stays a whole day, and only a start time past the due date (by stored instant, as the server compares them) moves the due date to it, as for a range without a start.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/property/utils/start-due.test.ts`

## Prior art

_not recorded_
