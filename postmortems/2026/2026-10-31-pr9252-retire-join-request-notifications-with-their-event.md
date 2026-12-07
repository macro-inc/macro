---
pr: 9252
title: "fix(calendar): retire join-request notifications with their event"
date: 2026-10-31
area: "calendar"
crates:
  - "calendar_events"
  - "macro_db_client"
  - "notification"
paths:
  - "crates/calendar_events/AGENTS.md"
  - "crates/calendar_events/src/outbound/pg/test/join_requests.rs"
  - "crates/calendar_events/src/outbound/pg/test/outlook.rs"
  - "crates/macro_db_client/migrations/20261030230443_calendar_event_join_request_notification_cleanup.sql"
  - "crates/notification/AGENTS.md"
  - "crates/notification/src/outbound/repository/test.rs"
  - "docs/agent-guide/calendar.md"
severity: user-facing
source: enriched
---

# fix(calendar): retire join-request notifications with their event

[#9252](https://github.com/macro-inc/macro/pull/9252), merged 2026-10-31.

## Symptom

Join-request notifications could outlive a deleted or cancelled calendar event and appear in notification lists or digests.

## Root cause

Deleting the event removed join request rows without retiring the notifications. A queued notification could also arrive after the event's removal.

## Fix

Database triggers remove the notifications on event deletion or cancellation and reject a late notification for a missing or cancelled event. The check locks the event row to order it with concurrent changes.

## How it was found

A dev data check found join-request notifications pointing at missing events.

## Prevention

`crates/calendar_events/src/outbound/pg/test/join_requests.rs` and `test/outlook.rs` cover event cleanup. `crates/notification/src/outbound/repository/test.rs` covers the notification path.

## Prior art

None found.
