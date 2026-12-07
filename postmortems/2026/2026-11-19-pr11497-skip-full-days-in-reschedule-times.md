---
pr: 11497
title: "fix(calendar): skip full days in reschedule times"
date: 2026-11-19
area: "calendar"
crates:
  - "calendar_scheduling"
paths:
  - "crates/calendar_scheduling/README.md"
  - "crates/calendar_scheduling/src/domain/ports.rs"
  - "crates/calendar_scheduling/src/domain/service.rs"
  - "crates/calendar_scheduling/src/domain/service/test.rs"
  - "crates/calendar_scheduling/src/outbound/postgres.rs"
  - "crates/calendar_scheduling/src/outbound/postgres/test.rs"
severity: user-facing
source: enriched
---

# fix(calendar): skip full days in reschedule times

[#11497](https://github.com/macro-inc/macro/pull/11497), merged 2026-11-19.

## Symptom

Reschedule could offer times on a day already at its daily booking limit, and selecting one returned a conflict.

## Root cause

The `replacement_slots` path checked time availability without using the daily count that `move_booking` enforced.

## Fix

Skip full schedule-local days in replacement slot generation using the existing daily count and booking limit. Add an exclusion to the count port for the booking being moved.

## How it was found

_not recorded_

## Prevention

Add full-day and self-exclusion tests in `crates/calendar_scheduling/src/domain/service/test.rs` and `outbound/postgres/test.rs`.

## Prior art

- [#11483](https://github.com/macro-inc/macro/pull/11483): Earlier change to daily count semantics for pending reschedules.
