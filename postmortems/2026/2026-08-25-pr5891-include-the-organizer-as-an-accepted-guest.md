---
pr: 5891
title: "fix(calendar): include the organizer as an accepted guest"
date: 2026-08-25
area: "calendar"
crates:
  - "calendar_events"
paths:
  - "crates/calendar_events/src/domain/models.rs"
  - "crates/calendar_events/src/domain/mutations.rs"
  - "crates/calendar_events/src/domain/mutations/test.rs"
  - "crates/calendar_events/src/inbound/mutation_router.rs"
  - "crates/calendar_events/src/inbound/toolset.rs"
  - "crates/calendar_events/src/outbound/email_service_mutations/test.rs"
  - "crates/calendar_events/src/outbound/google.rs"
  - "crates/calendar_events/src/outbound/google/test.rs"
severity: user-facing
source: enriched
---

# fix(calendar): include the organizer as an accepted guest

[#5891](https://github.com/macro-inc/macro/pull/5891), merged 2026-08-25.

## Symptom

Guests on a newly created calendar event did not see its organizer in the attendee list.

## Root cause

`create_event` in `calendar_events/src/domain/mutations.rs` forwarded only the attendees supplied by the HTTP or AI tool caller.

## Fix

`ensure_organizer_attendee` inserts the creation-target inbox as accepted or updates a case-insensitive match in the list. `google_attendees_body` serializes the explicit response status when set.

## How it was found

`create_includes_the_calendar_inbox` reproduced the missing organizer before the fix.

## Prevention

`crates/calendar_events/src/domain/mutations/test.rs` covers organizer insertion and duplicate avoidance. `crates/calendar_events/src/outbound/google/test.rs` checks explicit status and provider defaults.

## Prior art

None found.
