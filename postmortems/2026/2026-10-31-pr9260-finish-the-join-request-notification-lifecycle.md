---
pr: 9260
title: "fix(calendar): finish the join-request notification lifecycle"
date: 2026-10-31
area: "calendar"
crates:
  - "calendar_events"
  - "macro_db_client"
  - "model_notifications"
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/calendar-view/calendar-view.test.tsx"
  - "apps/web/src/features/calendar-view/calendar-view.tsx"
  - "crates/calendar_events/AGENTS.md"
  - "crates/calendar_events/src/outbound/pg/test/join_requests.rs"
  - "crates/macro_db_client/migrations/20261031034808_calendar_event_join_request_removed_notification_cleanup.sql"
  - "crates/model_notifications/src/metadata/calendar_join_request.rs"
  - "docs/agent-guide/calendar.md"
severity: user-facing
source: enriched
---

# fix(calendar): finish the join-request notification lifecycle

[#9260](https://github.com/macro-inc/macro/pull/9260), merged 2026-10-31.

## Symptom

Deleting a requester account could leave a stale calendar join-request notification. Opening an event by link could also leave its notification unread.

## Root cause

Request deletion cascaded without retiring the linked notification, and calendar link activation bypassed the selection read-marking path.

## Fix

Add notification cleanup when the request row is deleted. Share read marking in `calendar-view.tsx` between grid selection and canonical event link activation.

## How it was found

_not recorded_

## Prevention

`calendar-view.test.tsx` covers read marking on navigation. `calendar_events/src/outbound/pg/test/join_requests.rs` covers request and notification cleanup.

## Prior art

- [#9252](https://github.com/macro-inc/macro/pull/9252): Retired join-request notifications when their event disappeared.
- [#9256](https://github.com/macro-inc/macro/pull/9256): Retired them when the request was answered.
