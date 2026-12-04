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
source: backfilled
---

# fix(calendar): stop deletes flashing skeletons and the syncing banner

[#9349](https://github.com/macro-inc/macro/pull/9349), merged 2026-11-02.

## Symptom

_not recorded_

## Root cause

Deleting an event flashed open calendars. Team time off in the sidebar dropped to skeleton rows, teammates' out-of-office blocks left the grid, and "Syncing your calendar…" appeared above it. The delete itself had worked. Both effects come from the server telling clients something changed when, for them, nothing had. Both were reproduced on dev through the REST calendar path production uses.

## Fix

**Skeleton flash.** `team_ooo_changed` tells every open calendar to clear teammates' out-of-office rows before refetching. Any retirement raised it, because a retirement could not tell what it removed. A deleted meeting reaches each attendee's inbox sync over the following seconds, so one delete cleared the overlay once per sync, for the whole team. On dev one delete produced three flashes in ten seconds.

The overlay reads sources by their typed `event_type`, so the retirement statements now return whether a removed source was out of office. `RetiredCalendarEvent` carries that as `team_ooo_changed`, and the mutation nudge and the sync report read it instead of assuming the worst.

**Banner.** `mark_google_account_syncing` flipped the account to `syncing` at the start of every run, including quiet incremental polls. A read landing in that window got `syncing`, showed the import banner and started the 5 second poll. A `ready`, already synced account now stays `ready` for the run, as on Outlook.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
