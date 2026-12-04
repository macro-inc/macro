---
pr: 6824
title: "fix(calendar): stop retrying watches Google refuses to push for"
date: 2026-09-23
area: "calendar"
crates:
  - "calendar_events"
  - "macro_db_client"
paths:
  - ".sqlx/query-5304abc6555d1d641d913a0f29bbab17d495a6794c038e8eb5638f85ac6f737a.json"
  - ".sqlx/query-67d7e1d8c8fbdb033d85f41e6afbe24ab1ec1e99c282c8b3a95e62d50ee034af.json"
  - ".sqlx/query-d2757bbf252fdca55b1d9c15c55ee4bc09be6ba4225469f68eee9cef80299833.json"
  - "crates/calendar_events/src/domain/models.rs"
  - "crates/calendar_events/src/domain/models/test.rs"
  - "crates/calendar_events/src/domain/mutations.rs"
  - "crates/calendar_events/src/domain/mutations/test.rs"
  - "crates/calendar_events/src/domain/ports.rs"
  - "crates/calendar_events/src/domain/service.rs"
  - "crates/calendar_events/src/domain/service/test.rs"
  - "crates/calendar_events/src/outbound/google.rs"
  - "crates/calendar_events/src/outbound/google/test.rs"
  - "crates/calendar_events/src/outbound/pg.rs"
  - "crates/calendar_events/src/outbound/pg/test.rs"
  - "crates/macro_db_client/migrations/20260923032706_calendar_watch_unsupported.sql"
severity: user-facing
source: enriched
---

# fix(calendar): stop retrying watches Google refuses to push for

[#6824](https://github.com/macro-inc/macro/pull/6824), merged 2026-09-23.

## Symptom

Calendar sync retried push watches for unsupported calendars and repeatedly logged errors and warnings.

## Root cause

`watch_calendar` surfaced `pushNotSupportedForRequestedResource` as a generic failure, and renewal logic retried on each sync because it stored no refusal timestamp.

## Fix

`calendar_events` classifies the provider refusal as `PushUnsupported` and records `watch_unsupported_at` under the sync lease. `StoredGoogleCalendar::needs_watch_renewal` suppresses retry for seven days while polling continues. A successful watch clears the refusal.

## How it was found

Production logs showed about 150 watch warnings in two hours for the HTTP 400 provider refusal.

## Prevention

`crates/calendar_events/src/domain/models/test.rs`, `domain/service/test.rs`, `outbound/google/test.rs`, and `outbound/pg/test.rs` cover policy timing, refusal handling, error classification, and persistence.

## Prior art

None found.
