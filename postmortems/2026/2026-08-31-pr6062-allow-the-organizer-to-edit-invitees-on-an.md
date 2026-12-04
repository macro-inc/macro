---
pr: 6062
title: "fix(calendar): allow the organizer to edit invitees on an existing event"
date: 2026-08-31
area: "calendar"
crates:
  - "calendar_events"
  - "web"
paths:
  - "apps/web/src/features/calendar/components/composer/event-form-model.ts"
  - "apps/web/src/features/calendar/hooks/use-event-editor.ts"
  - "apps/web/src/features/calendar/utils/event-guest-editing.test.ts"
  - "apps/web/src/features/calendar/utils/event-guest-editing.ts"
  - "crates/calendar_events/src/domain/mutations.rs"
  - "crates/calendar_events/src/domain/mutations/test.rs"
  - "crates/calendar_events/src/domain/ports.rs"
  - "crates/calendar_events/src/domain/service/test.rs"
  - "crates/calendar_events/src/outbound/pg.rs"
severity: user-facing
source: enriched
---

# fix(calendar): allow the organizer to edit invitees on an existing event

[#6062](https://github.com/macro-inc/macro/pull/6062), merged 2026-08-31.

## Symptom

Organizers could not change the invitees of an existing calendar event.

## Root cause

The edit composer disabled guests and omitted them from updates. A replacement attendee list would also discard omitted RSVP and optional fields.

## Fix

Allow organizer guest edits and send the attendee list only when changed. In `crates/calendar_events/src/domain/mutations/`, carry forward retained attendees' stored response and optional status before saving.

## How it was found

_not recorded_

## Prevention

Cover guest editing in `apps/web/src/features/calendar/utils/event-guest-editing.test.ts` and attendee persistence in the calendar mutations and service tests.

## Prior art

None found.
