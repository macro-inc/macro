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
source: backfilled
---

# fix(calendar): normalize imported all-day date ranges

[#8917](https://github.com/macro-inc/macro/pull/8917), merged 2026-10-27.

## Symptom

_not recorded_

## Root cause

Google Calendar can return imported all-day events with identical start and end dates. Rejecting that interval aborts the entire sync batch, leaving unrelated events stale or missing.

## Fix

- Normalize matching all-day dates to one exclusive day in the Google adapter, including recurring instances and moved overrides.
- Preserve the original provider payload and read-only access; reversed ranges still fail validation.
- Cover snapshot and incremental sync, mixed event batches, recurrence identity, and date boundaries.

Calendar component preview with a normalized one-day occurrence and a timed event on the same date:

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
