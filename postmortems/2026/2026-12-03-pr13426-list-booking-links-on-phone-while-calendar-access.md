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
source: enriched
---

# fix(calendar): list booking links on phone while calendar access is off

[#13426](https://github.com/macro-inc/macro/pull/13426), merged 2026-12-03.

## Symptom

The phone calendar sidebar could hide saved booking links and show Connect calendar when no calendar could take bookings.

## Root cause

`calendar-sidebar.tsx` prioritized calendar eligibility over the saved booking page and its query status.

## Fix

Move the phone booking links into `booking-links-section.tsx` and follow the desktop state order. Show a saved booking link regardless of current eligibility, and show Connect calendar only when the query has confirmed there is no saved page.

## How it was found

_not recorded_

## Prevention

Added coverage against the booking page, calendar, and inbox queries in `calendar/browser-test/booking-links.browser.e2e.ts`.

## Prior art

None found.
