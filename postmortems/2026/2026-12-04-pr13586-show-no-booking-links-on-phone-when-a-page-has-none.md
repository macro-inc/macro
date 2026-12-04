---
pr: 13586
title: "fix(calendar): show No booking links on phone when a page has none"
date: 2026-12-04
area: "calendar"
crates:
  - "docs"
  - "web"
paths:
  - "apps/docs/product/calendar.mdx"
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/calendar-view/views/mobile/booking-links-section.tsx"
  - "apps/web/src/features/calendar/browser-test/booking-links.browser.e2e.ts"
  - "apps/web/src/features/calendar/browser-test/booking-links.tsx"
  - "apps/web/src/features/calendar/browser-test/stubs/view-shell.tsx"
  - "postmortems/2026/2026-12-04-pr13586-show-no-booking-links-on-phone-when-a-page-has-none.md"
severity: user-facing
source: written
---

# fix(calendar): show No booking links on phone when a page has none

[#13586](https://github.com/macro-inc/macro/pull/13586), merged 2026-12-04.

## Symptom

On a phone, the calendar sidebar's Booking links section showed no booking
link row for a saved booking page with no active links, where the desktop
sidebar shows No booking links with Create.

## Root cause

The phone section copied the desktop section's state order (loading, error,
Connect calendar) but not its last state, a loaded page with no active links,
so that case fell through the `Switch` to an empty list.

## Fix

Add desktop's empty row to the phone `Switch`, with the same component, copy
and icon. Its tap opens link creation, as the section's New booking link
button already does on phone.

## How it was found

Found while verifying #13426 on dev on a phone-sized screen.

## Prevention

`booking-links.browser.e2e.ts` now loads a saved page whose only link is
turned off, with calendar access off and on, and checks the row shows, leaves
Connect calendar out, and opens link creation when tapped. It fails without
the new state.

## Prior art

- #13426 moved the phone section onto desktop's state order and left out this
  state.
- #13006 added the No booking links row to the desktop sidebar only.
- #12792 gated the first booking link on a calendar that can take bookings;
  a saved page with no active links is a separate state from having no
  calendar, so the row is tested with calendar access off and on.
