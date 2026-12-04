---
pr: 0
title: "fix(scheduling): call booking links booking links in the delete confirmation and Insights"
date: 2026-12-04
area: "scheduling"
crates:
  - "docs"
  - "web"
paths:
  - "apps/web/src/features/scheduling/browser-test/booking.browser.e2e.ts"
  - "apps/web/src/features/scheduling/components/event-types-panel.tsx"
  - "apps/web/src/features/scheduling/components/insights-panel.tsx"
  - "apps/web/src/features/scheduling/views/bookings-view.tsx"
  - "apps/web/src/features/scheduling/views/owner-settings-section.tsx"
  - "docs/agent-guide/calendar.md"
severity: user-facing
source: written
---

# fix(scheduling): call booking links booking links in the delete confirmation and Insights

[#0](https://github.com/macro-inc/macro/pull/0), merged 2026-12-04.

## Symptom

Deleting a booking link asked "Delete this event type?" with a "Delete event type" button, though every other Scheduling screen calls it a booking link. Searching the list for nothing matching said "No matching event types". Insights said "All event types", "Popular event types" and "No event types booked in this period.", the Bookings filter was labelled "Filter bookings by event type", and deleting a schedule still in use said "Move event types to another schedule first."

## Root cause

The scheduling feature models a booking link as an `EventType`, and these strings, written with the first version of the feature, used the code's name instead of the product's. Later copy changes renamed the screens' other text to "booking link" but missed these.

## Fix

Each string now says booking link: "Delete this booking link? Existing bookings are kept." with "Delete booking link", "No matching booking links", "All booking links", "Filter booking links", "Popular booking links" ("Number of bookings by link"), "No bookings in this period.", "Filter by booking link" and "Move booking links to another schedule first." These screens aren't translated yet, so the text stays English with the rest of them.

## How it was found

A dev walk of the booking link editor deleted a throwaway link and read the confirmation.

## Prevention

`booking.browser.e2e.ts` opens a link's Delete and checks the confirmation's wording, then reads Booking links, Bookings and Insights, with their filters open, and fails on any visible text, label, placeholder or title that says "event type". The search test checks "No matching booking links".

## Prior art

None found. #13669 recorded "No matching event types" as the empty-search text; #12792, #12985, #13620 and #13713 already call it a booking link on the same screens.
