---
pr: 8860
title: "fix(calendar): store an Outlook organizer as holding their meeting"
date: 2026-10-26
area: "calendar"
crates:
  - "calendar_events"
  - "email_api_client"
  - "macro_db_client"
paths:
  - "crates/calendar_events/src/outbound/pg/test/outlook.rs"
  - "crates/email_api_client/src/outbound/outlook/calendar/normalize.rs"
  - "crates/email_api_client/src/outbound/outlook/calendar/test.rs"
  - "crates/macro_db_client/migrations/20261026191007_outlook_organizers_hold_their_meetings.sql"
  - "docs/agent-guide/calendar.md"
severity: user-facing
source: backfilled
---

# fix(calendar): store an Outlook organizer as holding their meeting

[#8860](https://github.com/macro-inc/macro/pull/8860), merged 2026-10-26.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

- **Normalization (`email_api_client` `outlook/calendar/normalize.rs`).** An organizer row Graph reports as unanswered (`"none"`, `"notResponded"` or missing) is stored as accepted. This is also what the normalizer already does when it adds an organizer Graph left off the list. Explicit answers and every other attendee keep their mapping.
- **Repair (`20261026191007_outlook_organizers_hold_their_meetings.sql`).** Graph's delta on the primary calendar resends only events that changed, so already-stored events would keep the old status until they next change. The migration rewrites the organizer's `needs_action` rows to `accepted` in three places:
  - the series attendees of Outlook entities;
  - their occurrences' attendees;
  - every Outlook copy's stored projection (`normalized_payload`), which change detection and restores replay.

  It logs one change-log upsert per event, so calendar caches refetch it. It follows the `DO` pattern of `20261024085050_delete_orphaned_calendar_event_grants.sql`: one read, then a commit per event. Each commit locks what a calendar write to that event locks, its rows and then its inbox's change counter last, so it adds no new deadlock pattern. A rerun finds nothing left to fix. The selection also catches an Outlook copy whose stored projection still holds the old status after its entity was fixed. Dev has 26 such events, all in one inbox.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
