---
pr: 11483
title: "fix(calendar): count a pending reschedule on the day it left"
date: 2026-11-19
area: "calendar"
crates:
  - "calendar_scheduling"
  - "macro_db_client"
paths:
  - ".sqlx/query-146ef8de35934203c8317557127898a07b5ddb19e165f41770635f6dd7441497.json"
  - ".sqlx/query-7f79ce9e1dbcb284bda1ccb12decd61ad0cdd61553ecf04b03d8753b4c49d8db.json"
  - ".sqlx/query-abb31e212ef12af3a0f32287744fd3a28165f17e450b5ef177435ea0c1d4e402.json"
  - ".sqlx/query-f42a6c4b7bccacdcd52b2b2c80bf1c19d42aae6c01fe33748f8d00dc22f35480.json"
  - "crates/calendar_scheduling/README.md"
  - "crates/calendar_scheduling/src/domain/ports.rs"
  - "crates/calendar_scheduling/src/domain/service.rs"
  - "crates/calendar_scheduling/src/domain/service/test.rs"
  - "crates/calendar_scheduling/src/outbound/postgres.rs"
  - "crates/calendar_scheduling/src/outbound/postgres/test.rs"
  - "crates/macro_db_client/migrations/20261119171842_scheduling_booking_processing.down.sql"
  - "crates/macro_db_client/migrations/20261119171842_scheduling_booking_processing.up.sql"
severity: user-facing
source: backfilled
---

# fix(calendar): count a pending reschedule on the day it left

[#11483](https://github.com/macro-inc/macro/pull/11483), merged 2026-11-19.

## Symptom

_not recorded_

## Root cause

A reschedule moves its row to the new time as soon as it starts (`move_booking`), before the host's calendar answers. From that moment the original day stopped counting it toward the booking link's daily limit. If someone booked that day in the meantime and the calendar then refused the move, the booking went back and the day ended up one over its limit.

## Fix

Booking (`reserve`), rescheduling (`move_booking`) and slot listing now share one count of the bookings that take a place on a day:

```
live bookings starting that day                (profile_id, starts_at) index
+ first-attempt moves out of that day          new partial index on processing
  still waiting on the calendar                rows, profile_id
```

Only a move refused on its first attempt is put back (`recovery::finish_operation`), so a move past its first attempt counts only on its new day. A move within one day is counted once.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
