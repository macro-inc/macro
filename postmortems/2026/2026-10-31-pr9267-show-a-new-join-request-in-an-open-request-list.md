---
pr: 9267
title: "fix(calendar): show a new join request in an open request list"
date: 2026-10-31
area: "calendar"
crates:
  - "calendar_events"
  - "document_storage_service"
paths:
  - "Cargo.lock"
  - "crates/calendar_events/AGENTS.md"
  - "crates/calendar_events/src/domain/join_requests.rs"
  - "crates/calendar_events/src/domain/mutations/test/join.rs"
  - "crates/calendar_events/src/domain/ports.rs"
  - "crates/calendar_events/src/outbound/pg/test/join_requests.rs"
  - "docs/agent-guide/calendar.md"
  - "services/document_storage_service/AGENTS.md"
  - "services/document_storage_service/Cargo.toml"
  - "services/document_storage_service/src/api/context.rs"
  - "services/document_storage_service/src/outbound/calendar_refresh.rs"
  - "services/document_storage_service/src/outbound/calendar_refresh/test.rs"
  - "services/document_storage_service/src/outbound/mod.rs"
  - "services/document_storage_service/src/server.rs"
severity: user-facing
source: backfilled
---

# fix(calendar): show a new join request in an open request list

[#9267](https://github.com/macro-inc/macro/pull/9267), merged 2026-10-31.

## Symptom

_not recorded_

## Root cause

Asking to join a shared event sent no refresh, so an open Requests to join list changed only when something else refetched it. A sharer's list caught up once their notification landed, but that delivery is queued, a muted category never sends it, and a delegate of the inbox holds no notification at all. A delegate's open list stayed stale until a reload.

## Fix

The ask now sends the signal answers already send, `calendar_changed`, once the request is stored and only when this ask created it.

```
POST /calendar-events/{id}/join-requests            (document_storage_service)
  open_join_request                                 row stored, opened = true
  calendar_changed(owner, inbox, team_ooo = false)  tracked task, the response does not wait
    owner + macro_user_links by link_id
      -> connection gateway: refresh_calendar { synced, link_id }
  notify_join_request                               queued, as before

open clients: refresh_calendar -> invalidate joinRequests -> refetch from the primary
```

The list's readers are the owner and delegates of the inbox holding the shared copy. Each inbox holds its own entity, so however many of its calendars hold the event there is one list and one nudge, and another inbox's copy has its own list. The signal names the sharer's inbox, so it goes only to those readers. The requester is never one: a reader's own view of the event is `OwnCopy`, which refuses the ask. A repeat ask and a refused ask return before the nudge. The client needs no change, since `refresh_calendar` already invalidates the list and the query stays enabled while the list is empty.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
