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
source: backfilled
---

# fix(calendar): allow the organizer to edit invitees on an existing event

[#6062](https://github.com/macro-inc/macro/pull/6062), merged 2026-08-31.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

The event edit composer hard-disabled the guests pill and never sent attendees on update, so invitees couldn't be changed after an event was created. This enables the guests pill for the event's organizer — read-only events and non-organizers stay read-only, since the replacement list is seeded without the viewer-as-guest and would otherwise drop them — and sends the attendee list on update only when it changed. Because a replacement attendee list drops omitted guests' RSVP and optional state (Google reads an omitted responseStatus as needs_action), update_event now carries each retained guest's stored response_status and is_optional forward before writing through to the provider.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/calendar/utils/event-guest-editing.test.ts`

## Prior art

_not recorded_
