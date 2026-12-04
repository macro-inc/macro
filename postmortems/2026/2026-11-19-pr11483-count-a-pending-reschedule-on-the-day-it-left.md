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
source: enriched
---

# fix(calendar): count a pending reschedule on the day it left

[#11483](https://github.com/macro-inc/macro/pull/11483), merged 2026-11-19.

## Symptom

A booking link could exceed its original day's daily limit when a pending reschedule failed.

## Root cause

`move_booking` moved the row before calendar confirmation, so the original day stopped counting it and could fill its spot.

## Fix

Use the same daily count for reservation, reschedule, and slot listing. Count a pending first-attempt move on both days until the calendar accepts it.

## How it was found

_not recorded_

## Prevention

Added pending move cases in `calendar_scheduling/src/domain/service/test.rs` and `outbound/postgres/test.rs`.

## Prior art

- [#11207](https://github.com/macro-inc/macro/pull/11207): Changed how the booking worker handles calendar refusal.
