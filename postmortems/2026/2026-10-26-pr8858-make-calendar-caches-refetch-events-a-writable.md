---
pr: 8858
title: "fix(calendar): make calendar caches refetch events a writable calendar organizes"
date: 2026-10-26
area: "calendar"
crates:
  - "calendar_events"
  - "macro_db_client"
paths:
  - "crates/calendar_events/AGENTS.md"
  - "crates/calendar_events/src/outbound/pg/test/organizer_calendar.rs"
  - "crates/macro_db_client/migrations/20261026184741_log_events_organized_by_a_writable_calendar.sql"
severity: user-facing
source: enriched
---

# fix(calendar): make calendar caches refetch events a writable calendar organizes

[#8858](https://github.com/macro-inc/macro/pull/8858), merged 2026-10-26.

## Symptom

Cached calendar events could still say only the organizer could edit, even when the inbox could write to the organizing calendar.

## Root cause

GraphQL refresh used `calendarChanges` entries, so unchanged event rows kept previously cached permissions.

## Fix

Add `20261026184741_log_events_organized_by_a_writable_calendar.sql` to log upserts for affected events. The cache then refetches them with recomputed capabilities.

## How it was found

_not recorded_

## Prevention

Updated `calendar_events/src/outbound/pg/test/organizer_calendar.rs`.

## Prior art

- [#8830](https://github.com/macro-inc/macro/pull/8830): Granted organizer capabilities for events on writable calendars.
