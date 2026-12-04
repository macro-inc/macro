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
source: backfilled
---

# fix(calendar): retire join-request notifications with their event

[#9252](https://github.com/macro-inc/macro/pull/9252), merged 2026-10-31.

## Symptom

_not recorded_

## Root cause

Deleting a calendar event cascades its `calendar_event_join_requests` rows, but nothing retires the `calendar_event_join_request` notification, so it stays `unseen` on the sharer until the 30-day retention removes it. On dev, almost every join-request notification points at an event that no longer exists.

The harm is small but real. The notification counts toward no badge: the Home and mobile dock dots read Soup items, which start from the `calendar_events` row, and Macro sets no app-icon badge. It does still come back from the notification list, so `ListNotifications` and the catch-me-up skill present a request nobody can answer, and it stays eligible for the digest email. An Outlook cancellation that keeps the row is worse: the row stays in Home with a request the sharer has nowhere to answer, because calendars, previews and exports all skip a cancelled event.

## Fix

Nothing on the server retires these notifications today: answering a request does not touch one, requests cannot be cancelled, and the only thing that clears one is the client marking it seen when the event opens. So there was no path to reuse on the calendar side.

Two triggers on `calendar_events` delete the event's join-request notifications, and a third on `notification` keeps a late one from being stored:

```
event row deleted ─────────────────────┐
  Macro delete, Google/Outlook          │
  tombstone or removal, disabled        ├─> DELETE FROM notification
  calendar, email_links cascade         │     │
status turns 'cancelled' ───────────────┘     ├─ cascades to user_notification
  Outlook keeps a cancelled meeting           ├─ leaves any pending digest
                                              └─ trg_notify_user_notification_deletes
                                                 -> listener -> open clients

queued notification reaches ingress
  └─ BEFORE INSERT guard: event gone or cancelled? skip the insert
     -> create_notification returns None, nothing is delivered, the message is acknowledged
```

The guard exists because DSS only queues the notification; `notification_service` writes it later. Usually that takes under 100 ms, but on dev several arrived minutes late, which is long enough to land after the cleanup and strand the notification again. The guard locks the event row `FOR SHARE` (a status update does not conflict with `FOR KEY SHARE`), so it waits for a delete or cancellation in flight, and whichever commits first the notification does not outlive the event.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
