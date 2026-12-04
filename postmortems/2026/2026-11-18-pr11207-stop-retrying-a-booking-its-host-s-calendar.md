---
pr: 11207
title: "fix(calendar): stop retrying a booking its host's calendar refuses"
date: 2026-11-18
area: "calendar"
crates:
  - "calendar_scheduling"
paths:
  - "crates/calendar_scheduling/README.md"
  - "crates/calendar_scheduling/src/domain/models.rs"
  - "crates/calendar_scheduling/src/domain/recovery.rs"
  - "crates/calendar_scheduling/src/domain/service.rs"
  - "crates/calendar_scheduling/src/domain/service/test.rs"
  - "crates/calendar_scheduling/src/inbound/router.rs"
  - "crates/calendar_scheduling/src/outbound/macro_services.rs"
  - "crates/calendar_scheduling/src/outbound/macro_services/test.rs"
  - "crates/calendar_scheduling/src/outbound/postgres.rs"
  - "crates/calendar_scheduling/src/outbound/postgres/test.rs"
  - "docs/design/calendar-scheduling-v1.md"
severity: user-facing
source: backfilled
---

# fix(calendar): stop retrying a booking its host's calendar refuses

[#11207](https://github.com/macro-inc/macro/pull/11207), merged 2026-11-18.

## Symptom

_not recorded_

## Root cause

Booking recovery retried every failed calendar write without end. The
calendar adapter mapped every calendar write error to
`Error::CalendarUnavailable`, so `finish_operation` could not tell a refusal
from an outage: it marked the booking failed, backed off to an hour, and
tried again forever. `recover_once` only added an "operator attention" error
log from the third attempt. On dev one booking whose host has no writable
calendar has been retried hourly for over six weeks (more than a thousand
attempts, each refused with `NoWritableCalendar`), for a meeting time that
has already passed.

## Fix

```
calendar write fails
  ├─ refused before reaching the provider ──► abandon now
  ├─ anything else, meeting still ahead ────► back off (5 min … 1 h), retry
  └─ anything else, meeting has started ────► abandon

abandon: booking stays failed, reservations kept, operation.abandonedAt set,
         recovery_at = NULL (never claimed again), one error log;
         the booking can now be cancelled, which releases the reservations
         once the calendar accepts the cancellation
```

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
