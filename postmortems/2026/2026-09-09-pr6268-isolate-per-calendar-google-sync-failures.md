---
pr: 6268
title: "fix(calendar): isolate per-calendar Google sync failures"
date: 2026-09-09
area: "calendar"
crates:
  - "calendar_events"
  - "macro_db_client"
  - "sdk"
  - "web"
paths:
  - ".sqlx/query-579009b8a97c81ee796f1109588b2b1e914ad489c967fa77ab8343ef969527d8.json"
  - ".sqlx/query-707e3644cb7cc2292b4b3415aee2802d5ea1c34c434b854b8bccd877e57cdcd4.json"
  - ".sqlx/query-96789ed93a8cfa77b5b52ad7ddf3d0dd91ed51285b810f0219a5b16414c6475b.json"
  - ".sqlx/query-9d1892f8bb8ba65131fa035ffe3e79f932f8668dd7dce998e2a885bcaf0d8bbf.json"
  - ".sqlx/query-d7c9243a18937c63aea0ffee3fa8aab0f711fb8d40d9990d5ead5212eb23f4ec.json"
  - ".sqlx/query-efae87e3ab644d9f07a4043e2df6acc2f791657ef69b764b7bcb59a660a7d19e.json"
  - "apps/web/src/features/calendar/components/SourceControls.test.tsx"
  - "apps/web/src/features/calendar/components/SourceControls.tsx"
  - "apps/web/src/features/calendar/hooks/use-calendar-sources.ts"
  - "apps/web/src/features/calendar/types.ts"
  - "apps/web/src/lib/service-clients/service-email/generated/schemas/index.ts"
  - "apps/web/src/lib/service-clients/service-email/generated/schemas/visibleCalendar.ts"
  - "apps/web/src/lib/service-clients/service-email/generated/schemas/visibleCalendarSyncError.ts"
  - "apps/web/src/lib/service-clients/service-email/openapi.json"
  - "crates/calendar_events/src/domain/models.rs"
  - "crates/calendar_events/src/domain/mutations/test.rs"
  - "crates/calendar_events/src/domain/ports.rs"
  - "crates/calendar_events/src/domain/service.rs"
  - "crates/calendar_events/src/domain/service/test.rs"
  - "crates/calendar_events/src/inbound/toolset/test.rs"
  - "crates/calendar_events/src/outbound/google.rs"
  - "crates/calendar_events/src/outbound/google/test.rs"
  - "crates/calendar_events/src/outbound/pg.rs"
  - "crates/calendar_events/src/outbound/pg/test.rs"
  - "crates/macro_db_client/migrations/20260908191815_calendar_per_calendar_sync_error.sql"
  - "docs/AGENT_GUIDE/surfaces.md"
  - "packages/sdk/generated/email/types.gen.ts"
  - "packages/sdk/specs/email.json"
severity: user-facing
source: enriched
---

# fix(calendar): isolate per-calendar Google sync failures

[#6268](https://github.com/macro-inc/macro/pull/6268), merged 2026-09-09.

## Symptom

An error reading a single provider calendar could fail the entire account sync.

## Root cause

The sync service propagated per-calendar read failures at the account level and classified unknown 4xx responses as terminal.

## Fix

Record each calendar's error and retry it on the next poll. Fail the run only when every synced calendar errors, treat unknown read 4xx responses as retryable, and expose persistent failures in `SourceControls.tsx`.

## How it was found

_not recorded_

## Prevention

Update calendar service and provider tests under `crates/calendar_events/src` and the warning badge test in `apps/web/src/features/calendar/components/SourceControls.test.tsx`.

## Prior art

None found.
