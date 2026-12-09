---
pr: 5548
title: "fix(calendar): missing css file import"
date: 2026-08-10
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/features/calendar/calendar-view.tsx"
severity: user-facing
source: enriched
---

# fix(calendar): missing css file import

[#5548](https://github.com/macro-inc/macro/pull/5548), merged 2026-08-10.

## Symptom

The calendar view rendered without its local styles.

## Root cause

`calendar-view.tsx` did not import `calendar.css`.

## Fix

The calendar view imports `./calendar.css`. The calendar module now loads its stylesheet when it is included.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
