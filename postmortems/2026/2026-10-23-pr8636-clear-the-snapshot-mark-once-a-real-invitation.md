---
pr: 8636
title: "fix(calendar): clear the snapshot mark once a real invitation reaches the copy"
date: 2026-10-23
area: "calendar"
crates:
  - "calendar_events"
paths:
  - "crates/calendar_events/AGENTS.md"
  - "crates/calendar_events/src/outbound/google.rs"
  - "crates/calendar_events/src/outbound/google/import.rs"
  - "crates/calendar_events/src/outbound/google/test/import.rs"
  - "crates/calendar_events/src/outbound/pg.rs"
  - "crates/calendar_events/src/outbound/pg/test.rs"
  - "docs/agent-guide/calendar.md"
severity: user-facing
source: backfilled
---

# fix(calendar): clear the snapshot mark once a real invitation reaches the copy

[#8636](https://github.com/macro-inc/macro/pull/8636), merged 2026-10-23.

## Symptom

_not recorded_

## Root cause

A snapshot (Add to calendar on a channel-shared event) is imported under the meeting's iCalendar UID with a private `macroSnapshot` marker. When the organizer later invites its owner, for example by accepting their request to join, Google delivers the invitation onto that same calendar event and keeps the private marker. Sync read the marker on every pass, so the real seat kept `is_snapshot`: no RSVP, no Edit, and the "Your copy of a shared event" note, even though answers now reach the meeting. The join-request walkthrough on dev on October 23 observed exactly this: same provider event id, the requester's row back at needs action, `is_snapshot` still true.

## Fix

The signal is the copy's attendee list as Google returns it:

```
marked copy, attendees == [calendar itself, answered]   -> still a snapshot
marked copy, another attendee row                       -> seat (an invitation arrived)
marked copy, calendar's row awaiting an answer          -> seat (an invitation arrived)
source stored as a seat                                 -> stays a seat on later syncs
```

The import writes exactly one attendee: the calendar, accepted. An invitation replaces that with the meeting's list. On dev, every one of the 1,293 synced events a viewer organizes with guests lists the organizer as an attendee row, so a Google meeting always brings at least one other row. A meeting can still list only the invitee (93 synced invitations on dev: 60 from non-Google organizers, 31 Google ones, 2 with a hidden guest list). For those, the signal is Google asking the calendar to answer again: Macro refuses RSVPs on snapshots, and a person answering in Google can only pick yes, no or maybe. Once they answer, that copy would look like the import again, so the Postgres upsert keeps a source that synced as a seat from turning back into a snapshot.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
