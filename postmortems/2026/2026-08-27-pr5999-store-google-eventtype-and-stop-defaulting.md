---
pr: 5999
title: "fix(calendar): store Google eventType and stop defaulting reminders on status events"
date: 2026-08-27
area: "calendar"
crates:
  - "calendar_events"
  - "macro_db_client"
  - "sdk"
  - "web"
paths:
  - ".sqlx/query-015309f7cfa2a1c087cea2debf574ce47ab31a8cf5d69817c28235605789fa95.json"
  - ".sqlx/query-038479edc9ca5b5ec65f8729b77ee3ae466d779973a064b09da232a6fe66836b.json"
  - ".sqlx/query-14ad26177f96192b0004726d0572b02133f44f00fc66b58ba291f8738d7abc0e.json"
  - ".sqlx/query-15cfd7c3ad14cb61788715f1890abdc06fe849aabd304ceb86f87562daf3f0e0.json"
  - ".sqlx/query-688f06e254bf86ce99c0cfe72061f31776da34a6d2fea1c80c648911bb91d591.json"
  - ".sqlx/query-9304a6dcea9284db39e8eeea9bfcb5a7b75861da2ef70c36726b8ba3f91f3a07.json"
  - ".sqlx/query-b1b0e6bfc305c5a54ae7648f70cb57890fba3f268ffd081bef06879a9f177028.json"
  - ".sqlx/query-dcb72c6cdb8e4cff572a124af818f4e777c5171c7e5e67808e6fd5a6c0f4599e.json"
  - "apps/web/src/features/calendar/components/EventDetails.tsx"
  - "apps/web/src/features/calendar/components/composer/create-calendar-event-form-controller.ts"
  - "apps/web/src/features/calendar/components/composer/event-form-model.ts"
  - "apps/web/src/features/calendar/types.ts"
  - "apps/web/src/features/calendar/utils/event-reminders.test.ts"
  - "apps/web/src/features/calendar/utils/event-reminders.ts"
  - "apps/web/src/lib/service-clients/service-email/generated/schemas/calendarEvent.ts"
  - "apps/web/src/lib/service-clients/service-email/generated/schemas/eventType.ts"
  - "apps/web/src/lib/service-clients/service-email/generated/schemas/index.ts"
  - "apps/web/src/lib/service-clients/service-email/openapi.json"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/calendarEvent.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/eventType.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/index.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/zod.ts"
  - "apps/web/src/lib/service-clients/service-storage/openapi.json"
  - "crates/calendar_events/src/domain/models.rs"
  - "crates/calendar_events/src/domain/models/test.rs"
  - "crates/calendar_events/src/domain/mutations/test.rs"
  - "crates/calendar_events/src/domain/service/test.rs"
  - "crates/calendar_events/src/inbound/toolset/test.rs"
  - "crates/calendar_events/src/outbound/google.rs"
  - "crates/calendar_events/src/outbound/google/test.rs"
  - "crates/calendar_events/src/outbound/pg.rs"
  - "crates/calendar_events/src/outbound/pg/test.rs"
  - "crates/macro_db_client/migrations/20260827175401_calendar_event_event_type.sql"
  - "packages/sdk/generated/email/index.ts"
  - "packages/sdk/generated/email/types.gen.ts"
  - "packages/sdk/generated/storage/index.ts"
  - "packages/sdk/generated/storage/types.gen.ts"
  - "packages/sdk/specs/email.json"
  - "packages/sdk/specs/storage.json"
severity: user-facing
source: backfilled
---

# fix(calendar): store Google eventType and stop defaulting reminders on status events

[#5999](https://github.com/macro-inc/macro/pull/5999), merged 2026-08-27.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Google reports `useDefault` reminders on status-style events (working location, out of office, focus time, birthdays) but never notifies for them, and ingestion dropped `eventType`, so Macro resolved the calendar's default popup reminder onto working-location events and fired phantom notifications. This stores `eventType` on synced events, resolves `useDefault` to nothing for status events in both firing-rebuild paths and the frontend (explicit overrides still apply), and clears calendar sync tokens so the next poll's full snapshot backfills the field on already-synced events.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/calendar/utils/event-reminders.test.ts`

## Prior art

_not recorded_
