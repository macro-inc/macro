---
pr: 9267
title: "fix(calendar): show a new join request in an open request list"
date: 2026-10-31
area: "calendar"
crates:
  - "calendar_events"
  - "document_storage_service"
paths:
  - "Cargo.lock"
  - "crates/calendar_events/AGENTS.md"
  - "crates/calendar_events/src/domain/join_requests.rs"
  - "crates/calendar_events/src/domain/mutations/test/join.rs"
  - "crates/calendar_events/src/domain/ports.rs"
  - "crates/calendar_events/src/outbound/pg/test/join_requests.rs"
  - "docs/agent-guide/calendar.md"
  - "services/document_storage_service/AGENTS.md"
  - "services/document_storage_service/Cargo.toml"
  - "services/document_storage_service/src/api/context.rs"
  - "services/document_storage_service/src/outbound/calendar_refresh.rs"
  - "services/document_storage_service/src/outbound/calendar_refresh/test.rs"
  - "services/document_storage_service/src/outbound/mod.rs"
  - "services/document_storage_service/src/server.rs"
severity: user-facing
source: enriched
---

# fix(calendar): show a new join request in an open request list

[#9267](https://github.com/macro-inc/macro/pull/9267), merged 2026-10-31.

## Symptom

An open Requests to join list could stay stale after a new request, especially for delegates who receive no notification.

## Root cause

The join-request mutation queued a notification but did not publish the calendar refresh that open lists consume.

## Fix

`request_to_join` emits `calendar_changed` for the shared copy's inbox after inserting a new request. The refresh reaches the owner and delegates and causes their open lists to refetch.

## How it was found

_not recorded_

## Prevention

`crates/calendar_events/src/domain/mutations/test/join.rs`, `crates/calendar_events/src/outbound/pg/test/join_requests.rs`, and `services/document_storage_service/src/outbound/calendar_refresh/test.rs` cover request creation and reader refresh.

## Prior art

- [#9263](https://github.com/macro-inc/macro/pull/9263): Added the refresh behavior for requests answered elsewhere.
