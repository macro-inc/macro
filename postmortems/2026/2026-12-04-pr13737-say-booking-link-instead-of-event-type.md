---
pr: 13737
title: "fix(scheduling): say booking link instead of event type across Scheduling"
date: 2026-12-04
area: "scheduling"
crates:
  - "docs"
  - "web"
paths:
  - "apps/web/src/features/scheduling/browser-test/booking-link-editor.browser.e2e.ts"
  - "apps/web/src/features/scheduling/browser-test/booking.browser.e2e.ts"
  - "apps/web/src/features/scheduling/components/event-types-panel.tsx"
  - "apps/web/src/features/scheduling/components/insights-panel.tsx"
  - "apps/web/src/features/scheduling/core/types.ts"
  - "apps/web/src/features/scheduling/views/bookings-view.tsx"
  - "apps/web/src/features/scheduling/views/owner-settings-section.tsx"
  - "docs/agent-guide/calendar.md"
severity: user-facing
source: written
---

# fix(scheduling): say booking link instead of event type across Scheduling

[#13737](https://github.com/macro-inc/macro/pull/13737), merged 2026-12-04.

## Symptom

Deleting a booking link asked "Delete this event type?" with a "Delete event type" button, though the rest of Scheduling calls it a booking link. A search matching no link said "No matching event types". Insights said "All event types", "Popular event types" and "No event types booked in this period.", its filter was named "Filter event types" and Bookings' "Filter bookings by event type". Deleting a schedule still in use said "Move event types to another schedule first.", and the link editor's errors said "Give this event a title." and "Another event uses this link."

## Root cause

Scheduling models a booking link as an `EventType`, and these strings, written with the first version of the feature (#6608), used the code's name instead of the product's. The redesign that named the feature booking links (#8005) renamed the search, the new-link title and Bookings' "All event types", but moved these strings without renaming them.

## Fix

Each string now says booking link: "Delete this booking link? Existing bookings are kept." with "Delete booking link", "No matching booking links", "All booking links", "Popular booking links", "No bookings in this period.", "Move booking links to another schedule first.", "Give this booking link a title." and "Another booking link uses this link." Both filters are named "Filter by booking link", as the docs say "Filter by link". "Popular booking links" drops its description, which repeated the title. These screens aren't translated yet, so the text stays English like the rest of them.

## How it was found

A dev walk of the booking link editor deleted a throwaway link and read the confirmation.

## Prevention

`booking.browser.e2e.ts` opens a link's Delete and checks the confirmation's wording, then reads Booking links, Bookings and Insights, with their filters open, and fails on any visible text, label, placeholder or title that says "event type"; its search test checks "No matching booking links". `booking-link-editor.browser.e2e.ts` checks the editor's missing-title and taken-link errors.

## Prior art

- #8005 renamed the neighbouring strings to booking link and left these; this finishes that rename.
- #13669 recorded "No matching event types" as the empty-search text.
