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
source: enriched
---

# fix(scheduling): hide the Booking links tooltip while its menu is open

[#12985](https://github.com/macro-inc/macro/pull/12985), merged 2026-12-02.

## Symptom

The Booking links tooltip could cover the first item in its open calendar menu.

## Root cause

`calendar-actions.tsx` allowed the tooltip to stay visible while the menu was open.

## Fix

The booking actions track the menu's open state and suppress its tooltip while open. The menu items remain visible.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
