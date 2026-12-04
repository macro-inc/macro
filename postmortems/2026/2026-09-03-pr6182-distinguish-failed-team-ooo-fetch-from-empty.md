---
pr: 6182
title: "fix(calendar): distinguish failed team OOO fetch from empty result"
date: 2026-09-03
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-calendar/components/SidePanelSections.tsx"
  - "apps/web/src/features/calendar/hooks/use-team-ooo.ts"
severity: user-facing
source: backfilled
---

# fix(calendar): distinguish failed team OOO fetch from empty result

[#6182](https://github.com/macro-inc/macro/pull/6182), merged 2026-09-03.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

The calendar side panel's "Team out of office" section showed "No time off in the next 90 days" whether the request returned nothing or failed. It now renders a loading skeleton while pending and "Couldn't load time off" on error, keeping the empty copy only for a genuine empty result. The grid overlay keeps degrading to no events on failure since its own state is driven by the occurrences query.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
