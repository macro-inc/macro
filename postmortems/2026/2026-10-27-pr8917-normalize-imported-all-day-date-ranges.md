---
pr: 8917
title: "fix(calendar): normalize imported all-day date ranges"
date: 2026-10-27
area: "calendar"
crates:
  - "calendar_events"
paths:
  - "Cargo.lock"
  - "crates/calendar_events/AGENTS.md"
  - "crates/calendar_events/Cargo.toml"
  - "crates/calendar_events/src/outbound/google.rs"
  - "crates/calendar_events/src/outbound/google/test.rs"
  - "crates/calendar_events/src/outbound/google/test/all_day.rs"
  - "crates/calendar_events/src/outbound/google/test/points.rs"
  - "docs/agent-guide/calendar.md"
  - "docs/agent-guide/media/calendar-import/one-day.png"
severity: user-facing
source: enriched
---

# fix(calendar): normalize imported all-day date ranges

[#8917](https://github.com/macro-inc/macro/pull/8917), merged 2026-10-27.

## Symptom

Importing an all-day calendar event with identical start and end dates could abort sync for the whole batch.

## Root cause

`google_time` in `calendar_events/src/outbound/google.rs` passed equal dates straight into the exclusive all-day interval. Later validation rejected the empty interval.

## Fix

The Google adapter maps equal dates to an exclusive one-day range for imported events, including recurrence instances and overrides. It retains the original provider payload and rejects reversed ranges.

## How it was found

_not recorded_

## Prevention

`crates/calendar_events/src/outbound/google/test/all_day.rs` adds sync and boundary coverage, and `crates/calendar_events/src/outbound/google/test/points.rs` changes related import coverage.

## Prior art

- [#7762](https://github.com/macro-inc/macro/pull/7762): Earlier handling for zero-length imported calendar events.
