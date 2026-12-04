---
pr: 13426
title: "fix(calendar): list booking links on phone while calendar access is off"
date: 2026-12-03
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/calendar-view/views/mobile/booking-links-section.tsx"
  - "apps/web/src/features/calendar-view/views/mobile/calendar-sidebar.tsx"
  - "apps/web/src/features/calendar/browser-test/booking-links.browser.e2e.ts"
  - "apps/web/src/features/calendar/browser-test/booking-links.html"
  - "apps/web/src/features/calendar/browser-test/booking-links.tsx"
  - "apps/web/src/features/calendar/browser-test/stubs/view-shell.tsx"
  - "apps/web/src/features/calendar/browser-test/vite.config.ts"
severity: user-facing
source: backfilled
---

# fix(calendar): list booking links on phone while calendar access is off

[#13426](https://github.com/macro-inc/macro/pull/13426), merged 2026-12-03.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

On phone, the calendar sidebar's Booking links showed Connect calendar in place of saved booking links whenever none of the person's calendars could take bookings, such as a Gmail inbox without calendar access. The phone section now follows the desktop section's states: Connect calendar only before a booking page has been saved, and never while the page is loading or after an error. The section moves to its own phone view file and gets a browser regression over the real booking page, calendar and inbox queries.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/calendar/browser-test/booking-links.browser.e2e.ts`
- `apps/web/src/features/calendar/browser-test/booking-links.html`
- `apps/web/src/features/calendar/browser-test/booking-links.tsx`
- `apps/web/src/features/calendar/browser-test/stubs/view-shell.tsx`
- `apps/web/src/features/calendar/browser-test/vite.config.ts`

## Prior art

_not recorded_
