---
pr: 11727
title: "fix(calendar): show booking availability on the calendar's clock"
date: 2026-11-23
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/features/scheduling/components/availability-panel.tsx"
  - "apps/web/src/features/scheduling/components/booking-card.tsx"
  - "apps/web/src/features/scheduling/components/booking-details-dialog.tsx"
  - "apps/web/src/features/scheduling/components/bookings-panel.tsx"
  - "apps/web/src/features/scheduling/core/availability-month.ts"
  - "apps/web/src/features/scheduling/core/booking-list.test.ts"
  - "apps/web/src/features/scheduling/core/booking-list.ts"
  - "apps/web/src/features/scheduling/views/booking-receipt-view.test.tsx"
  - "apps/web/src/features/scheduling/views/bookings-view.tsx"
  - "apps/web/src/features/scheduling/views/owner-settings-section.tsx"
  - "apps/web/src/features/scheduling/views/schedule-fields-view.test.tsx"
  - "apps/web/src/features/scheduling/views/schedule-fields-view.tsx"
  - "apps/web/src/features/scheduling/views/settings-view.test.tsx"
severity: user-facing
source: backfilled
---

# fix(calendar): show booking availability on the calendar's clock

[#11727](https://github.com/macro-inc/macro/pull/11727), merged 2026-11-23.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

The owner's booking screens picked 12 or 24 hours from the locale, so a calendar set to 24-hour still showed 9:00 AM–5:00 PM in the availability list and 2:00 PM on booked meetings. The owner side now follows the persisted calendar time format (`useCalendarPreferences`): the owner settings view passes it to the availability list, the schedule editor's 12h/24h toggle starts from it (the toggle still switches only that editor and doesn't change the calendar setting), and the Bookings list passes it to its cards and details dialog through an optional `hour12` on the shared `core/booking-list` formatters, unset keeping the locale's clock as in #11701. The visitor side (public booking page, slot picker, receipt and reschedule form) and the forms builder's booking cards pass no clock and are unchanged.

Left out: the weekly-hours editor's native `<input type="time">` fields render on the browser's clock, which no preference can set.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/scheduling/core/booking-list.test.ts`
- `apps/web/src/features/scheduling/views/booking-receipt-view.test.tsx`
- `apps/web/src/features/scheduling/views/schedule-fields-view.test.tsx`
- `apps/web/src/features/scheduling/views/settings-view.test.tsx`

## Prior art

_not recorded_
