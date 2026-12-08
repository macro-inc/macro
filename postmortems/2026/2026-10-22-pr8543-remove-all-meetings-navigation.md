---
pr: 8543
title: "fix(booking-links): remove all meetings navigation"
date: 2026-10-22
area: "booking-links"
crates:
  - "web"
paths:
  - ".agents/skills/git/SKILL.md"
  - "apps/web/src/features/scheduling/components/booking-picker.tsx"
  - "apps/web/src/features/scheduling/views/public-booking-view.tsx"
  - "docs/agent-guide/calendar.md"
severity: user-facing
source: enriched
---

# fix(booking-links): remove all meetings navigation

[#8543](https://github.com/macro-inc/macro/pull/8543), merged 2026-10-22.

## Symptom

An event's public booking picker included an All meetings action.

## Root cause

`public-booking-view.tsx` supplied an event chooser callback, and `BookingPicker` rendered navigation when it was present.

## Fix

Remove the All meetings control and its callback from `booking-picker.tsx`. Remove the corresponding chooser path from the public booking view.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
