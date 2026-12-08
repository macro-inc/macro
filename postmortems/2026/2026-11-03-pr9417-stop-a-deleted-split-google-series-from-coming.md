---
pr: 9417
title: "fix(calendar): stop a deleted split Google series from coming back"
date: 2026-11-03
area: "calendar"
crates:
  - "calendar_events"
paths:
  - "crates/calendar_events/AGENTS.md"
  - "crates/calendar_events/src/domain/mutations/copy_writes.rs"
  - "crates/calendar_events/src/domain/mutations/test.rs"
  - "crates/calendar_events/src/outbound/google.rs"
  - "crates/calendar_events/src/outbound/google/test.rs"
  - "crates/calendar_events/src/outbound/google/test/truncate.rs"
severity: user-facing
source: enriched
---

# fix(calendar): stop a deleted split Google series from coming back

[#9417](https://github.com/macro-inc/macro/pull/9417), merged 2026-11-03.

## Symptom

Deleting This and following events on a split Google series could make the old event reappear. A repeat could fail and roll back removal.

## Root cause

Google could return a replacement event with a new ID for an in-place split, while the old source remained active until sync.

## Fix

`copy_writes.rs` persists the replacement and then retires the addressed source when the returned ID differs. `google.rs` treats a canceled series as gone before attempting truncation.

## How it was found

The chip reappeared in a development test on a real split series, and production traces showed failed repeat deletes.

## Prevention

`calendar_events/src/domain/mutations/test.rs` and `outbound/google/test/truncate.rs` cover replacement and canceled series.

## Prior art

None found.
