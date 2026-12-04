---
pr: 6086
title: "fix(calendar): sort reminder-surfaced inbox rows by delivery time"
date: 2026-09-01
area: "calendar"
crates:
  - "calendar_events"
  - "macro_db_client"
  - "models_soup"
  - "sdk"
  - "soup"
  - "web"
paths:
  - ".sqlx/query-1bede2b2eb81d0630d25445b218c0c40defd431d4986e4470cf9139487c47dac.json"
  - ".sqlx/query-5392d04a21e2f3c41dc84a6193f1cd004c9c571ae61a47c448a4f1e28f678255.json"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/index.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/soupCalendarEventSoupPropertiesField.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/soupCalendarEventSoupPropertiesFieldLastReminderFiredAt.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/zod.ts"
  - "apps/web/src/lib/service-clients/service-storage/openapi.json"
  - "crates/calendar_events/src/domain/ports.rs"
  - "crates/calendar_events/src/domain/reminder_dispatch.rs"
  - "crates/calendar_events/src/domain/reminder_dispatch/test.rs"
  - "crates/calendar_events/src/outbound/pg.rs"
  - "crates/macro_db_client/migrations/20260831210545_calendar_events_last_reminder_fired_at.sql"
  - "crates/macro_db_client/migrations/20260831210608_calendar_events_owner_activity_index.sql"
  - "crates/models_soup/src/calendar_event.rs"
  - "crates/models_soup/src/item.rs"
  - "crates/soup/src/outbound/pg_soup_repo/calendar_event.rs"
  - "crates/soup/src/outbound/pg_soup_repo/calendar_event/test.rs"
  - "crates/soup/src/outbound/pg_soup_repo/expanded/dynamic.rs"
  - "crates/soup/src/outbound/pg_soup_repo/grouping/test.rs"
  - "packages/sdk/generated/storage/types.gen.ts"
  - "packages/sdk/specs/storage.json"
severity: user-facing
source: enriched
---

# fix(calendar): sort reminder-surfaced inbox rows by delivery time

[#6086](https://github.com/macro-inc/macro/pull/6086), merged 2026-09-01.

## Symptom

A calendar reminder could surface a Signal row far down the inbox at the event's old modification time.

## Root cause

The calendar list's recency queries and `SoupItem` merge key used the provider's event update timestamp even after a reminder delivered.

## Fix

Reminder dispatch records the latest successful delivery in `last_reminder_fired_at`. A migration backfills it from existing notifications, and the calendar query, grouped list, and merge key sort by the later of delivery and update.

## How it was found

_not recorded_

## Prevention

`crates/calendar_events/src/domain/reminder_dispatch/test.rs` checks recording on delivery success and failure. The list tests in `crates/soup/src/outbound/pg_soup_repo/calendar_event/test.rs` and `crates/soup/src/outbound/pg_soup_repo/grouping/test.rs` add recency coverage.

## Prior art

None found.
