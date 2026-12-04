---
pr: 11151
title: "fix(calendar): stop rebuilding a Google calendar on every poll"
date: 2026-11-17
area: "calendar"
crates:
  - "calendar_events"
  - "email_e2e"
paths:
  - ".sqlx/query-a20bf5603b5e86aacc5062199c50de3687d0644113c469908482b204335ca9fb.json"
  - "crates/calendar_events/src/outbound/pg.rs"
  - "crates/calendar_events/src/outbound/pg/test/source_access.rs"
  - "crates/email_e2e/tests/calendar_sync.rs"
  - "docs/design/calendar-team-sharing.md"
severity: user-facing
source: enriched
---

# fix(calendar): stop rebuilding a Google calendar on every poll

[#11151](https://github.com/macro-inc/macro/pull/11151), merged 2026-11-17.

## Symptom

A Google calendar could perform a full sync on every poll despite successfully saving a token each time.

## Root cause

In `calendar_events/src/outbound/pg.rs`, a stale source role could trigger token invalidation repeatedly. A full snapshot intentionally kept the newer stored source and its prior role.

## Fix

When checking source role mismatches, consider only sources seen at or after the last successful calendar sync. This limits the reset after a verification snapshot while preserving stored source freshness.

## How it was found

Production traces showed about 8,000 full reads for one calendar with a token committed each time.

## Prevention

Add repository and sync regressions in `calendar_events/src/outbound/pg/test/source_access.rs` and `crates/email_e2e/tests/calendar_sync.rs`.

## Prior art

None found.
