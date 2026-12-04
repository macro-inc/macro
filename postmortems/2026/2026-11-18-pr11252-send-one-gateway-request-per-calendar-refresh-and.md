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
source: enriched
---

# fix(calendar): send one gateway request per calendar refresh and none for an echo

[#11252](https://github.com/macro-inc/macro/pull/11252), merged 2026-11-18.

## Symptom

One calendar change sent a gateway request per viewer and teammate. A Google sync echo could send the entire fan-out a second time.

## Root cause

The refresh helper made individual requests, and Google sync counted unchanged events returned by the provider as changes.

## Fix

Batch the recipients through `ConnectionGatewayClient::refresh_calendars`. Use `events_changed` in the Google report to count real writes, avoiding refreshes for unchanged echoes.

## How it was found

_not recorded_

## Prevention

Calendar service tests add `a_sync_that_reads_back_what_macro_stored_reports_no_change`.

## Prior art

None found.
