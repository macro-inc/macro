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
source: backfilled
---

# fix(calendar): retire a join request's notification when it is answered

[#9256](https://github.com/macro-inc/macro/pull/9256), merged 2026-10-31.

## Symptom

_not recorded_

## Root cause

Nothing on the server retired a `calendar_event_join_request` notification when its request was answered. Only the client marks it seen when the event opens, so an answer from a delegate, through the API or by an agent left the sharer's notification unseen, listed by `ListNotifications` and catch-me-up, and eligible for the digest email, for a request that was already settled. #9252 listed this as its follow-up.

## Fix

A trigger on the request row deletes the notification when the request leaves `pending`, and #9252's insert guard now also checks the request:

```
request leaves 'pending' ─────> DELETE the notification for this request
  an answer from anyone,          │
  by any path                     ├─ cascades to every recipient's user_notification
                                  ├─ leaves any pending digest
                                  └─ trg_notify_user_notification_deletes
                                     -> listener -> open clients

queued notification reaches ingress
  └─ BEFORE INSERT guard: event gone or cancelled, or request no longer pending?
     skip the insert -> create_notification returns None, the message is acknowledged
```

**Several requests on one event.** A notification is keyed to the event, not the request, and several people can ask to join one event. The event and type narrow the delete by index, and `metadata->>'requestId'` picks the answered request's notification, so another open request keeps its own. Rows on dev confirm the key, and a test in `model_notifications` pins it, since the SQL reads a serde field name.

**Late arrivals.** DSS only queues these notifications. The guard locks the request `FOR SHARE`, which conflicts with the update that answers it, so it waits for an answer in flight: whichever commits first, the notification does not outlive the open request. It locks the event first, the order a delete reaches the two rows through the cascade, so the two cannot deadlock.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
