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
source: backfilled
---

# fix(calendar): finish the join-request notification lifecycle

[#9260](https://github.com/macro-inc/macro/pull/9260), merged 2026-10-31.

## Symptom

_not recorded_

## Root cause

#9252 and #9256 retire a `calendar_event_join_request` notification when its event goes and when its request is answered. Two gaps remained.

**Account deletion.** Deleting a requester's account cascades their request away and left its notification behind: the sharer kept a listed, digest-eligible row about a request the event no longer shows. #9256 named this as a follow-up.

**Opening by link.** Opening the event from a link left the notification unseen, with the request and its buttons on screen. That could have been deliberate while the request is open, so it was checked against the other surfaces first, and it is not:

| Open | Marks the notification seen, request still open |
| --- | --- |
| Grid click, Home row, notifications panel | yes |
| A document's `entity_access_requested`, the closest type, when the document opens by any route | yes |
| A link to the event | no |

Seen also dismisses nothing. `newestRowNotification` keeps every notification that is not done, so the row stays listed until the request is settled, and only the unread dot and digest eligibility change. The cause is a guard, not a rule: `CalendarView` skips the read write on an aimed landing because a list activation has already marked its row, and a link has no row behind it.

## Fix

The request row gets a delete trigger, as it has an answer trigger:

```
"User" delete ──cascade──┐
                         ├─> request row deleted ──> DELETE its notification
event delete ───cascade──┘                            (by requestId)
     │                                                 ├─ cascades to user_notification
     └─> event cleanup: DELETE the event's             ├─ leaves any pending digest
         notifications, in the same transaction        └─ published to open clients
```

**The two cleanups do not conflict.** An event delete reaches both in one transaction. Whichever runs first leaves nothing for the other, so each notification is deleted and published once.

**The lock order is unchanged.** The trigger runs after the delete holds the request and locks only `notification` rows, which the insert guard never waits on.

| Writer | Locks |
| --- | --- |
| Insert guard | event, then request |
| Event delete | event, then request |
| Account delete | request only |

An account delete takes no event row because a requester never owns the event they ask to join (`JoinEligibility::OwnCopy` refuses it). A queued insert behind the delete finds no request and is skipped; a delete behind a queued insert waits for it to commit, then finds the row it stored.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/calendar-view/calendar-view.test.tsx`

## Prior art

_not recorded_
