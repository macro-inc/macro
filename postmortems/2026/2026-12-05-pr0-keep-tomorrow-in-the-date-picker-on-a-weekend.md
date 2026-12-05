---
pr: 0
title: "fix(dates): keep Tomorrow in the date picker on a weekend"
date: 2026-12-05
area: "dates"
crates:
  - "apps/web"
paths:
  - "apps/web/src/lib/core/util/dateSearch/useDateSearch.ts"
  - "apps/web/src/lib/core/util/dateSearch/useDateSearch.test.ts"
severity: user-facing
source: written
---

# fix(dates): keep Tomorrow in the date picker on a weekend

[#0](https://github.com/macro-inc/macro/pull/0). Pending merge.

## Symptom

On a Saturday the date pickers built on `useDateSearch` (Send later,
snooze, date properties) showed no Tomorrow row, and on a Sunday no Today row.
The email end-to-end schedule tests, which pick Tomorrow, failed on every
run from Saturday 00:00 UTC.

## Root cause

With an empty query the hook lists the first five presets that are still in
the future. End of week is the end of Sunday, so on a Saturday it is the same
moment as Tomorrow, and on a Sunday the same as Today, once the default time
of day is applied to both. The pickers key their options by date, so of two
options on one moment only one row is shown, and it was End of week.

## Fix

The empty-query list keeps the first preset for each moment before it cuts
the list to five, so the nearer-sounding name stays and the fifth row is the
next preset instead of a duplicate.

## How it was found

The schedule tests of the email browser suite failed on main on a Saturday
while waiting for the Tomorrow option; the picker listed End of week in its
place.

## Prevention

Unit tests in `useDateSearch.test.ts` pin the presets on a Saturday and on a
Sunday, each moment offered once under its nearest name. Both fail without
the fix.

## Prior art

None found.
