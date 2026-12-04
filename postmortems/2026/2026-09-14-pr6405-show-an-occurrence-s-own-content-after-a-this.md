---
pr: 6405
title: "fix(calendar): show an occurrence's own content after a this_event edit"
date: 2026-09-14
area: "calendar"
crates:
  - "calendar_events"
paths:
  - ".sqlx/query-011685c3f1ce2931cb599481ebd7388d8ee0c96ffbaa51d6a43ad6dc5b9d40ff.json"
  - "crates/calendar_events/src/domain/models.rs"
  - "crates/calendar_events/src/domain/mutations.rs"
  - "crates/calendar_events/src/domain/mutations/test.rs"
  - "crates/calendar_events/src/outbound/pg.rs"
  - "crates/calendar_events/src/outbound/pg/test.rs"
severity: user-facing
source: backfilled
---

# fix(calendar): show an occurrence's own content after a this_event edit

[#6405](https://github.com/macro-inc/macro/pull/6405), merged 2026-09-14.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

`calendar_event_overrides` already stores an exception's title, description, location, and status (sync and the mutation readback both populate it from Google's `recurringEventId` instances), but the occurrence listing only ever read override attendees back. `list_occurrences` now left-joins the override for each occurrence's `recurrence_id` and overlays its content on the returned event and on every calendar copy in `sources`, mirroring how the override attendee list already shadows the series list. The overlay is one helper on the model (`CalendarEvent::apply_occurrence_content`) so the adapter and the domain apply the same rule: a field the exception leaves unset inherits the series value.

The mutation response is fixed alongside. An occurrence-scoped update (and an occurrence-scoped RSVP) persists the series echo as before, but the returned event now reads as the edited occurrence: the exception's content, time, and attendee list overlay the canonical event. Without this the `UpdateCalendarEvent` tool and the REST client are told the description they just wrote did not change.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
