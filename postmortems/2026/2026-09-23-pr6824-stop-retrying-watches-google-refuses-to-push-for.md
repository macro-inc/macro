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
source: backfilled
---

# fix(calendar): stop retrying watches Google refuses to push for

[#6824](https://github.com/macro-inc/macro/pull/6824), merged 2026-09-23.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

This is the full shape from the task, not the minimum one.

- **Adapter:** `provider_response_error` classifies the `pushNotSupportedForRequestedResource` reason as a new `GoogleProviderErrorKind::PushUnsupported`. `watch_calendar` drops `err` from its `#[tracing::instrument]`, so a refusal no longer logs at error level. Other watch failures are still logged at `warn` by the domain, with the error attached.
- **Domain:** when the watch fails with `PushUnsupported`, the backfill logs one `info` line and calls a new `CalendarBackfillRepository::record_watch_unsupported` port under the same lease fence as `record_watch_channel`. The renewal check (`watch_expires_at` within 12h) moved to `StoredGoogleCalendar::needs_watch_renewal`, which also returns false while a refusal is less than 7 days old (`WATCH_UNSUPPORTED_RETRY_INTERVAL`). Every other watch error takes the existing `warn` path unchanged.
- **Schema:** a new nullable `calendars.watch_unsupported_at timestamptz` column. `record_watch_channel` sets it back to NULL, so a calendar that later accepts a watch drops out of the skip.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
