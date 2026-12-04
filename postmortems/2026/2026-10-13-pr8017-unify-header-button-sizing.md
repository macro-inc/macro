---
pr: 8017
title: "fix(calendar): unify header button sizing"
date: 2026-10-13
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/features/calendar/components/CalendarSettingsDropdown.tsx"
  - "apps/web/src/features/scheduling/calendar-actions.tsx"
severity: user-facing
source: enriched
---

# fix(calendar): unify header button sizing

[#8017](https://github.com/macro-inc/macro/pull/8017), merged 2026-10-13.

## Symptom

The calendar's booking and settings controls were smaller than the adjacent date and search controls.

## Root cause

`calendar-actions.tsx` used the small button variant, and the inline `CalendarSettingsDropdown` used the medium icon variant.

## Fix

Booking controls use the large variant with responsive icon sizing. The inline calendar settings gear uses the large icon variant.

## How it was found

User feedback identified uneven sizing in the calendar header.

## Prevention

No new regression test added.

## Prior art

None found.
