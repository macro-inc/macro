---
pr: 11237
title: "fix(calendar): undo a booking move the host's calendar refuses"
date: 2026-11-18
area: "calendar"
crates:
  - "calendar_scheduling"
paths:
  - ".sqlx/query-51460044bcd559f7bd4f736786de74681260ed36429b886cdfb14215cf2a28ed.json"
  - ".sqlx/query-dd0c184d2f11e6e7886970c545ae6e712d36c17d1b4ae86c7d421d8e1151dd3d.json"
  - "crates/calendar_scheduling/README.md"
  - "crates/calendar_scheduling/src/domain/recovery.rs"
  - "crates/calendar_scheduling/src/domain/service/test.rs"
  - "crates/calendar_scheduling/src/outbound/administration_client.rs"
  - "crates/calendar_scheduling/src/outbound/administration_client/test.rs"
  - "crates/calendar_scheduling/src/outbound/postgres.rs"
  - "crates/calendar_scheduling/src/outbound/postgres/test.rs"
  - "docs/design/calendar-scheduling-v1.md"
severity: user-facing
source: backfilled
---

# fix(calendar): undo a booking move the host's calendar refuses

[#11237](https://github.com/macro-inc/macro/pull/11237), merged 2026-11-18.

## Symptom

_not recorded_

## Root cause

When a host's calendar refused a booking's move (no writable calendar, a
read-only calendar, an event the host can no longer see), recovery abandoned
the operation and left the booking failed at the requested time. The booking
kept both the old and the new interval reserved, while the calendar event had
never moved. The booker's meeting still sat at the original time on the
calendar, the booking said something else, and the time the move asked for
stayed blocked for other bookers.

## Fix

```
reschedule ─► move_booking (new time, both intervals, processing)
          └─► calendar move
                ├─ ok ─────────────────────────────► confirmed at the new time
                ├─ refused, first attempt ─────────► back to the original time and
                │                                    status, new interval released, 422
                ├─ refused after an uncertain one ─► abandoned at the requested time
                └─ other failure ──────────────────► retried until the meeting starts
```

A refusal is decided before anything reaches the calendar, so on the first
attempt nothing moved. A later attempt runs only because an earlier one left
no recorded outcome (a crash, or a failure such as a lost response or a
read-back error that may follow a write that landed). That event may already
be at the new time, so it keeps the abandon behavior from #11207.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
