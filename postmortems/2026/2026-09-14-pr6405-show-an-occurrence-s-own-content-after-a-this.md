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
source: enriched
---

# fix(calendar): show an occurrence's own content after a this_event edit

[#6405](https://github.com/macro-inc/macro/pull/6405), merged 2026-09-14.

## Symptom

An edited recurring occurrence reverted to the series description after a refresh even though the provider saved the exception.

## Root cause

The occurrence read path overlaid attendee data but left descriptive fields sourced from the series. The update response also returned the master.

## Fix

Apply override content in `CalendarEvent::apply_occurrence_content` for listings and source copies. Return the occurrence overlay from single-occurrence updates and RSVP mutations.

## How it was found

An HTTP capture showed both the mutation response and the refetch carrying the old series fields.

## Prevention

Cover override reads and mutation responses in `crates/calendar_events/src/outbound/pg/test.rs` and `crates/calendar_events/src/domain/mutations/test.rs`.

## Prior art

- [#6347](https://github.com/macro-inc/macro/pull/6347): introduced occurrence-scoped event editing.
