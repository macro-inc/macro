---
pr: 13669
title: "fix(scheduling): hide search over the connect calendar prompt"
date: 2026-12-04
area: "scheduling"
crates:
  - "docs"
  - "web"
paths:
  - "apps/web/src/features/scheduling/browser-test/booking.browser.e2e.ts"
  - "apps/web/src/features/scheduling/browser-test/fixture.tsx"
  - "apps/web/src/features/scheduling/views/booking-workspace-view.tsx"
  - "docs/agent-guide/calendar.md"
severity: user-facing
source: written
---

# fix(scheduling): hide search over the connect calendar prompt

[#13669](https://github.com/macro-inc/macro/pull/13669), merged 2026-12-04.

## Symptom

A person with no calendar saw a search control above "Connect your calendar" on Booking links and Availability, on desktop and phone, with nothing to search. Typing into it on Booking links replaced the prompt with "No matching event types".

## Root cause

The prompt replaced each tab's content in `owner-settings-section.tsx`, but the workspace header in `booking-workspace-view.tsx` decides whether to show its search, the phone search bars and the search hotkey from the tab alone, never from whether the owner is waiting for a calendar.

## Fix

The workspace view hides the header search, the phone search bars and the search hotkey on Booking links and Availability while `awaitingCalendar()` holds, and stops applying a search typed earlier (for a team, or before the calendars loaded) to the prompt's list, which would otherwise replace the prompt with no field left to clear it. Bookings keeps its search.

## How it was found

Verifying the connect-calendar prompt on dev and on a local stack, by keyboard: Tab reached the search before Connect calendar.

## Prevention

`booking.browser.e2e.ts` checks both tabs on desktop and on a touch phone, and walks a search typed for a team back to the personal prompt, with the search shortcut finding no search there and focusing Bookings' search. They fail without the fix.

## Prior art

- [#12792](https://github.com/macro-inc/macro/pull/12792): made a connected calendar a prerequisite for the personal booking link and added the Booking links prompt.
- [#12984](https://github.com/macro-inc/macro/pull/12984): added the same prompt to Availability and Booking page; neither touched the header search.
