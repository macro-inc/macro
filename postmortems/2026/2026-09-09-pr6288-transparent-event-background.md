---
pr: 6288
title: "fix(calendar): transparent event background"
date: 2026-09-09
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/features/calendar/calendar.css"
severity: user-facing
source: enriched
---

# fix(calendar): transparent event background

[#6288](https://github.com/macro-inc/macro/pull/6288), merged 2026-09-09.

## Symptom

_not recorded_

## Root cause

Calendar event backgrounds and several related rules used `--color-surface`.

## Fix

`calendar.css` replaces those references with `--color-panel`. The affected event styling uses the panel color.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
