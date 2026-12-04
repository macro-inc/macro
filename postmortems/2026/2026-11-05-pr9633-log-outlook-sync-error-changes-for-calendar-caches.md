---
pr: 9633
title: "fix(calendar): log Outlook sync error changes for calendar caches"
date: 2026-11-05
area: "calendar"
crates:
  - "calendar_events"
  - "macro_db_client"
paths:
  - ".sqlx/query-1efb2374db84fd648f2f43e00ca122eecab96b69a7bc0128e920a2b467c21da1.json"
  - ".sqlx/query-599a42d00923771e0fb8a6a36d845dba18b117b256392e6ad5b28c9f5ac143d4.json"
  - "crates/calendar_events/AGENTS.md"
  - "crates/calendar_events/src/outbound/pg.rs"
  - "crates/calendar_events/src/outbound/pg/outlook.rs"
  - "crates/calendar_events/src/outbound/pg/test/changes.rs"
  - "crates/calendar_events/src/outbound/pg/test/outlook.rs"
  - "crates/macro_db_client/migrations/20261105002046_log_outlook_calendars_for_their_sync_error.sql"
severity: user-facing
source: enriched
---

# fix(calendar): log Outlook sync error changes for calendar caches

[#9633](https://github.com/macro-inc/macro/pull/9633), merged 2026-11-05.

## Symptom

A cached Outlook calendar could keep showing a sync error after recovery, or fail to show a new one.

## Root cause

Outlook sync wrote the error state without an `UpsertCalendar` log entry, while the GraphQL calendar cache followed that log after its initial list read.

## Fix

The Outlook Postgres write path emits `UpsertCalendar` when the visible sync error appears, changes, or clears. Routine rounds and repeated identical errors do not create a change entry.

## How it was found

_not recorded_

## Prevention

`crates/calendar_events/src/outbound/pg/test/outlook.rs` covers Outlook sync error transitions and `test/changes.rs` updates change-log coverage.

## Prior art

None found.
