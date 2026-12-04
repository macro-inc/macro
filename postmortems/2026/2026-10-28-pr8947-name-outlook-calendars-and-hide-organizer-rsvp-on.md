---
pr: 8947
title: "fix(calendar): name outlook calendars and hide organizer rsvp on cards"
date: 2026-10-28
area: "calendar"
crates:
  - "calendar_events"
  - "web"
paths:
  - "apps/web/src/features/calendar-view/components/EventRsvpSection.test.tsx"
  - "apps/web/src/features/calendar-view/components/EventRsvpSection.tsx"
  - "apps/web/src/features/calendar/utils/calendar-label.ts"
  - "apps/web/src/features/calendar/utils/event-attribution.test.ts"
  - "apps/web/src/features/calendar/utils/event-attribution.ts"
  - "crates/calendar_events/AGENTS.md"
  - "crates/calendar_events/src/domain/capabilities.rs"
  - "crates/calendar_events/src/domain/capabilities/test.rs"
  - "docs/agent-guide/calendar.md"
severity: user-facing
source: backfilled
---

# fix(calendar): name outlook calendars and hide organizer rsvp on cards

[#8947](https://github.com/macro-inc/macro/pull/8947), merged 2026-10-28.

## Symptom

_not recorded_

## Root cause

The details card of an Outlook event had two problems.

- The calendar row read "Calendar" and did not say which calendar holds the event. Microsoft names the default calendar of every Outlook account "Calendar", and the card printed that name as it came. The calendar pickers already label a primary calendar by its inbox address.
- On an event the viewer organizes, the card offered Yes, Maybe, and No with Yes pressed. Macro stores an Outlook organizer as an accepted attendee, so `ViewerCapabilities::for_access` granted `rsvp`, and the card did not read `viewerCan.rsvp`. Microsoft Graph keeps the organizer's response fixed ([responseStatus](https://learn.microsoft.com/en-us/graph/api/resources/responsestatus?view=graph-rest-1.0)), and the Outlook adapter refuses an organizer's answer with `NotAttendee`. Every click returned a 409 and the card rolled the answer back.

Add guests works for an Outlook organizer through the full attendee-list write, so it stays.

## Fix

- `ViewerCapabilities::for_access` grants `rsvp` to an organizer only on a Google copy.
- `EventRsvpSection` shows the `Going?` footer only when `viewerCan.rsvp` is true, and drops its own read-only and snapshot checks because the backend already withholds every capability there. Google guests, Outlook guests, and a Google organizer listed as a guest keep the footer.
- The card's calendar row uses `calendarDisplayLabel`, the label the pickers use, which now accepts a calendar without an inbox address. A Google primary calendar that its owner renamed now shows the account email on the card, as it already does in the pickers.
- Update the calendar agent guide and the `calendar_events` agent guide.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/calendar-view/components/EventRsvpSection.test.tsx`
- `apps/web/src/features/calendar/utils/event-attribution.test.ts`

## Prior art

_not recorded_
