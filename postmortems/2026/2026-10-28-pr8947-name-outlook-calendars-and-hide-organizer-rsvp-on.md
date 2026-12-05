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
source: enriched
---

# fix(calendar): name outlook calendars and hide organizer rsvp on cards

[#8947](https://github.com/macro-inc/macro/pull/8947), merged 2026-10-28.

## Symptom

An Outlook event card could show only Calendar as its calendar name and display RSVP controls to the organizer.

## Root cause

The attribution row used the raw provider calendar name. The backend granted RSVP to the organizer as an accepted attendee, and the card did not consult the capability.

## Fix

Reuse `calendarDisplayLabel` for event attribution and use `viewerCan.rsvp` in `EventRsvpSection.tsx`. Narrow organizer RSVP capability to Google copies in `ViewerCapabilities::for_access`.

## How it was found

_not recorded_

## Prevention

Update `EventRsvpSection.test.tsx`, `event-attribution.test.ts` and `crates/calendar_events/src/domain/capabilities/test.rs`.

## Prior art

None found.
