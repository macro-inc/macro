---
pr: 11252
title: "fix(calendar): send one gateway request per calendar refresh and none for an echo"
date: 2026-11-18
area: "calendar"
crates:
  - "calendar_events"
  - "calendar_service"
  - "connection_gateway_client"
  - "email_e2e"
paths:
  - ".sqlx/query-62754ab04fe75278b96c6be10c65b3335f9dc2aa94573c2b1ad08f4da28246a2.json"
  - "Cargo.lock"
  - "crates/calendar_events/src/domain/models.rs"
  - "crates/calendar_events/src/domain/service.rs"
  - "crates/calendar_events/src/domain/service/test.rs"
  - "crates/connection_gateway_client/src/client/calendar.rs"
  - "crates/email_e2e/src/lib.rs"
  - "crates/email_e2e/src/macro_services.rs"
  - "crates/email_e2e/tests/calendar_shares.rs"
  - "crates/email_e2e/tests/calendar_team.rs"
  - "services/calendar_service/AGENTS.md"
  - "services/calendar_service/Cargo.toml"
  - "services/calendar_service/src/calendar_refresh.rs"
  - "services/calendar_service/src/pubsub_util.rs"
  - "services/calendar_service/src/pubsub_util/test.rs"
severity: user-facing
source: backfilled
---

# fix(calendar): send one gateway request per calendar refresh and none for an echo

[#11252](https://github.com/macro-inc/macro/pull/11252), merged 2026-11-18.

## Symptom

_not recorded_

## Root cause

A calendar change sends a refresh to the inbox's viewers and one to every teammate of theirs, each as its own request to the connection gateway. A write by a member of a team of n therefore costs n + 1 gateway requests, each with its own spans in calendar-service and the gateway. For Google the whole fan-out also goes out twice per user action. The write sends its own refresh, and a few seconds later the sync that reads back the write's echo sends another. That sync counts every event Google returned as a change, even one that matches what the write stored.

## Fix

- **One request per fan-out.** `cg_refresh_calendar` sends every refresh for one inbox change in a single `batch_send_unique` call (`ConnectionGatewayClient::refresh_calendars`), the way `refresh_email_for_users` batches email refreshes. The inbox's owner and delegates get `synced`, and their teammates get `team_sharing_changed`. A sharing change (`cg_refresh_team_calendar`) is one batch too.
- **No teammate refresh for a viewer who shares nothing.** Teammates see nothing of a user whose team sharing setting is `none`, so changes on that user's inbox refresh none of their teammates. A sharing change still reaches every teammate, and the sharer, whatever the new setting: turning sharing off is itself what teammates must see.
- **Google echoes stay quiet.** `GoogleBackfillRunReport` now counts `events_changed`, the upserts that created or rewrote a row. `changed()` reads it together with the retirements and the out-of-office hint, instead of counting every event returned and every tombstone. The sync after a write through Macro finds the row as the write left it (`CalendarEventChange::Unchanged`), and the tombstone after a delete finds the source already gone, so neither sends a second refresh.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `crates/email_e2e/tests/calendar_shares.rs`
- `crates/email_e2e/tests/calendar_team.rs`

## Prior art

_not recorded_
