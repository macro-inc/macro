---
pr: 10935
title: "fix(calendar): clear the tablet dock, drop dead touch preview header"
date: 2026-11-16
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/features/calendar-view/components/CalendarSidebar.tsx"
  - "apps/web/src/features/calendar-view/components/Header.test.tsx"
  - "apps/web/src/features/calendar-view/components/Header.tsx"
  - "docs/agent-guide/calendar.md"
severity: user-facing
source: enriched
---

# fix(calendar): clear the tablet dock, drop dead touch preview header

[#10935](https://github.com/macro-inc/macro/pull/10935), merged 2026-11-16.

## Symptom

The floating tablet dock covered most of the calendar sidebar Settings button.

## Root cause

The footer did not reserve the floating dock inset.

## Fix

Add `--mobile-content-inset-bottom` to the sidebar footer's touch padding. Remove unused inline-preview controls from the touch branch of the calendar header.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/calendar-view/components/Header.test.tsx` verifies the phone header relies on the bottom New action.

## Prior art

None found.
