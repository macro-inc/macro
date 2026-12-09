---
pr: 9256
title: "fix(calendar): retire a join request's notification when it is answered"
date: 2026-10-31
area: "calendar"
crates:
  - "calendar_events"
  - "macro_db_client"
  - "model_notifications"
  - "notification"
paths:
  - "crates/calendar_events/AGENTS.md"
  - "crates/calendar_events/src/outbound/pg/test/join_requests.rs"
  - "crates/calendar_events/src/outbound/pg/test/outlook.rs"
  - "crates/macro_db_client/migrations/20261031013525_calendar_event_join_request_answer_notification_cleanup.sql"
  - "crates/model_notifications/src/metadata/calendar_join_request.rs"
  - "crates/model_notifications/src/metadata/test.rs"
  - "crates/notification/AGENTS.md"
  - "docs/agent-guide/calendar.md"
severity: user-facing
source: enriched
---

# fix(calendar): retire a join request's notification when it is answered

[#9256](https://github.com/macro-inc/macro/pull/9256), merged 2026-10-31.

## Symptom

A calendar join request could leave a notification after someone answered it through another path.

## Root cause

The server never retired the notification when request status changed, and delayed queued inserts did not check the request's current state.

## Fix

Migration `20261031013525_calendar_event_join_request_answer_notification_cleanup.sql` deletes the corresponding notification when the request leaves pending. Its insert guard skips notifications for requests that are no longer pending.

## How it was found

_not recorded_

## Prevention

`calendar_events/src/outbound/pg/test/join_requests.rs` and `outlook.rs` cover cleanup and guarded inserts.

## Prior art

- [#9252](https://github.com/macro-inc/macro/pull/9252): Added join-request notification cleanup for cancelled or removed events.
