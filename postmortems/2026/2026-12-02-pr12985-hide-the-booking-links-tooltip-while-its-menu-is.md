---
pr: 12985
title: "fix(scheduling): hide the Booking links tooltip while its menu is open"
date: 2026-12-02
area: "scheduling"
crates:
  - "web"
paths:
  - "apps/web/src/features/scheduling/calendar-actions.tsx"
severity: user-facing
source: backfilled
---

# fix(scheduling): hide the Booking links tooltip while its menu is open

[#12985](https://github.com/macro-inc/macro/pull/12985), merged 2026-12-02.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

The calendar's Booking links button kept its "Booking links" tooltip up while its menu was open, covering the first item. It now hides the tooltip while the menu is open, as the call controls and the saved-view sharing button already do.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
