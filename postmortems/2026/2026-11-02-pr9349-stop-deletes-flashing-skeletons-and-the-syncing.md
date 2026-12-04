---
pr: 9349
title: "fix(calendar): stop deletes flashing skeletons and the syncing banner"
date: 2026-11-02
area: "calendar"
crates:
  - "calendar_events"
paths:
  - ".sqlx/query-1892e66d6c081f67180fb6861ab295ff5b00d50735ee97a7c4ec47d63af2a815.json"
  - ".sqlx/query-1d39053f6f37d224aa56c139e14eab3d4a1641ac7ba5560ad03f566a4965632f.json"
  - ".sqlx/query-2dfe18f6ac1335ed2c5984df2f77e38417a6ecbe59551b9d580b01ee6dcba766.json"
  - ".sqlx/query-a61695a62ad708963c16f12b74e0741973b02e380340d222ca9e796fbd9b5cfd.json"
  - ".sqlx/query-a748e258fba7a7f4264d7729fe5850f42d02ceb6ef98b722f2a55f5dd0df2d58.json"
  - ".sqlx/query-b686dd32c4ce2ee977aff0ccdf0ca18985be170631af2ddcc2caaac151904fde.json"
  - "crates/calendar_events/AGENTS.md"
  - "crates/calendar_events/src/domain/mutations.rs"
  - "crates/calendar_events/src/domain/mutations/test.rs"
  - "crates/calendar_events/src/domain/ports.rs"
  - "crates/calendar_events/src/domain/service.rs"
  - "crates/calendar_events/src/domain/service/test.rs"
  - "crates/calendar_events/src/outbound/pg.rs"
  - "crates/calendar_events/src/outbound/pg/test.rs"
  - "docs/agent-guide/calendar.md"
  - "docs/design/calendar-team-sharing.md"
severity: user-facing
source: enriched
---

# fix(calendar): stop deletes flashing skeletons and the syncing banner

[#9349](https://github.com/macro-inc/macro/pull/9349), merged 2026-11-02.

## Symptom

Deleting a regular calendar event could flash out-of-office skeletons and show the calendar sync banner.

## Root cause

Every retirement raised `team_ooo_changed`, and routine Google polls temporarily marked ready accounts as syncing.

## Fix

`RetiredCalendarEvent` carries whether a removed source was out-of-office so the mutation and sync report clear the overlay only when needed. Routine Google syncs preserve the ready state.

## How it was found

The production REST path was reproduced in development, where one delete caused multiple flashes.

## Prevention

`calendar_events/src/domain/mutations/test.rs`, `domain/service/test.rs`, and `outbound/pg/test.rs` cover retirement and sync-state behavior.

## Prior art

- [#8150](https://github.com/macro-inc/macro/pull/8150): Preserved team out-of-office rows during unrelated syncs.
