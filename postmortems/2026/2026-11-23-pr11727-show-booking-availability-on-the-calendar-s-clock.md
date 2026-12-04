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
source: enriched
---

# fix(calendar): show booking availability on the calendar's clock

[#11727](https://github.com/macro-inc/macro/pull/11727), merged 2026-11-23.

## Symptom

Owner booking views could show a 12-hour clock when the calendar was set to 24-hour time.

## Root cause

The booking settings and formatting helpers used the locale default instead of the saved calendar time format.

## Fix

The owner scheduling views pass `useCalendarPreferences` through to availability, cards, and details. `booking-list` accepts the clock preference, and the schedule editor starts with that format.

## How it was found

_not recorded_

## Prevention

`booking-list.test.ts`, `settings-view.test.tsx`, and `schedule-fields-view.test.tsx` cover the owner clock and editor initialization.

## Prior art

- [#11701](https://github.com/macro-inc/macro/pull/11701): Added locale-based clock behavior used by the shared booking formatter.
