---
pr: 7762
title: "fix(calendar): preserve imported point events across sync and cache"
date: 2026-10-08
area: "calendar"
crates:
  - "cache-core"
  - "cache-turso"
  - "calendar_events"
  - "calendar_scheduling"
  - "client"
  - "macro_db_client"
  - "sdk"
  - "web"
paths:
  - ".sqlx/query-6324a86788fa01ce25e2440f0ae0bdeb160386e08a08a7b9d388eaeceb79b081.json"
  - ".sqlx/query-930a7c65f953793b5279d182c50bbb4bf710b4b8861201c1b5c068074a005c4c.json"
  - ".sqlx/query-a7e5ec2e4ad17eb542f4a5c5b0328bcf9fabb4835a641d02f307279ff26af8de.json"
  - ".sqlx/query-c101454ec5644bd0e219cc112b975205f73c5e2853ee4ad5e213249fb5c2aee5.json"
  - ".sqlx/query-c24c56dc8063f9c911e9d839dbea07785d609f3edadb5853cafec4944f83dd40.json"
  - ".sqlx/query-daf4ceb8675891ee6383e3e5c6edb5a6fe628ce324423e8aefd430af3c490b7a.json"
  - ".sqlx/query-fedcb133dd9ba625014a0aee5129c3e3cfd470cc4f0c008cb1a670e6333535b7.json"
  - "apps/web/src/features/calendar-team/components/team-event-details.tsx"
  - "apps/web/src/features/calendar-team/queries/map.test.ts"
  - "apps/web/src/features/calendar/availability/availability.test.ts"
  - "apps/web/src/features/calendar/components/EventContent.tsx"
  - "apps/web/src/features/calendar/components/EventDetails.tsx"
  - "apps/web/src/features/calendar/components/composer/create-calendar-event-form-controller.test.ts"
  - "apps/web/src/features/calendar/components/composer/create-calendar-event-form-controller.ts"
  - "apps/web/src/features/calendar/components/composer/event-form-model.ts"
  - "apps/web/src/features/calendar/hooks/use-event-editor.test.ts"
  - "apps/web/src/features/calendar/hooks/use-event-editor.ts"
  - "apps/web/src/features/calendar/types.test.ts"
  - "apps/web/src/features/calendar/types.ts"
  - "apps/web/src/features/calendar/utils/calendar-date.ts"
  - "apps/web/src/features/calendar/utils/event-interaction.ts"
  - "apps/web/src/features/meetings/core/next-meeting-badge.test.ts"
  - "apps/web/src/features/meetings/core/next-meeting-badge.ts"
  - "apps/web/src/features/meetings/core/upcoming-calendar-events.test.ts"
  - "apps/web/src/features/meetings/core/upcoming-calendar-events.ts"
  - "apps/web/src/lib/graphql-cache/worker/browser-test/calendar-points.browser.e2e.ts"
  - "apps/web/src/lib/graphql-cache/worker/browser-test/calendar-points.html"
  - "apps/web/src/lib/graphql-cache/worker/browser-test/calendar-points.ts"
  - "apps/web/src/lib/graphql-cache/worker/browser-test/playwright.config.ts"
  - "apps/web/src/lib/graphql-cache/worker/browser-test/playwright.production.config.ts"
  - "apps/web/src/lib/graphql-cache/worker/browser-test/vite.config.ts"
  - "apps/web/src/lib/queries/calendar/tests/mutations.test.tsx"
  - "apps/web/src/lib/service-clients/service-calendar/generated/schemas/eventTimeOneOf.ts"
  - "apps/web/src/lib/service-clients/service-calendar/openapi.json"
  - "apps/web/src/lib/service-clients/service-email/generated/schemas/eventTimeOneOf.ts"
  - "apps/web/src/lib/service-clients/service-email/openapi.json"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/eventTimeOneOf.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/zod.ts"
  - "apps/web/src/lib/service-clients/service-storage/openapi.json"
  - "apps/web/tests/calendar-team/README.md"
  - "apps/web/tests/calendar-team/browser.ts"
  - "crates/calendar_events/src/domain/models.rs"
  - "crates/calendar_events/src/domain/models/test.rs"
  - "crates/calendar_events/src/domain/mutations.rs"
  - "crates/calendar_events/src/domain/mutations/test.rs"
  - "crates/calendar_events/src/domain/service/test.rs"
  - "crates/calendar_events/src/domain/team/models.rs"
  - "crates/calendar_events/src/domain/team/service.rs"
  - "crates/calendar_events/src/domain/team/service/test.rs"
  - "crates/calendar_events/src/domain/team_availability.rs"
  - "crates/calendar_events/src/domain/team_availability/test.rs"
  - "crates/calendar_events/src/outbound/google.rs"
  - "crates/calendar_events/src/outbound/google/test.rs"
  - "crates/calendar_events/src/outbound/google/test/points.rs"
  - "crates/calendar_events/src/outbound/pg.rs"
  - "crates/calendar_events/src/outbound/pg/test.rs"
  - "crates/calendar_events/src/outbound/pg/test/point_events.rs"
  - "crates/calendar_events/src/outbound/pg/test/team_sync_coverage.rs"
  - "crates/calendar_events/src/outbound/pg_team.rs"
  - "crates/calendar_events/src/outbound/pg_team/ooo.rs"
  - "crates/calendar_scheduling/src/domain/availability.rs"
  - "crates/calendar_scheduling/src/domain/availability/test.rs"
  - "crates/calendar_scheduling/src/domain/service.rs"
  - "crates/calendar_scheduling/src/domain/service/test.rs"
  - "crates/calendar_scheduling/src/outbound/macro_services.rs"
  - "crates/client/README.md"
  - "crates/client/cache-core/src/calendar.rs"
  - "crates/client/cache-core/src/calendar/test.rs"
  - "crates/client/cache-turso/src/storage/calendar.rs"
  - "crates/client/cache-turso/src/storage/calendar/test.rs"
  - "crates/client/cache-turso/tests/shared_conformance.rs"
  - "crates/client/cache-turso/tests/shared_conformance/calendar_points.rs"
  - "crates/macro_db_client/migrations/20261008012008_calendar_allow_google_point_events.sql"
  - "crates/macro_db_client/migrations/20261008021238_validate_calendar_point_event_constraints.sql"
  - "crates/macro_db_client/migrations/20261008021304_index_calendar_point_occurrences.sql"
  - "docs/AGENT_GUIDE/surfaces.md"
  - "docs/calendar-team-sharing.md"
  - "packages/sdk/generated/calendar/types.gen.ts"
  - "packages/sdk/generated/email/types.gen.ts"
  - "packages/sdk/generated/storage/types.gen.ts"
  - "packages/sdk/specs/calendar.json"
  - "packages/sdk/specs/email.json"
  - "packages/sdk/specs/storage.json"
severity: user-facing
source: enriched
---

# fix(calendar): preserve imported point events across sync and cache

[#7762](https://github.com/macro-inc/macro/pull/7762), merged 2026-10-08.

## Symptom

Google Calendar sync could stop when it encountered an imported event with equal start and end times.

## Root cause

Event normalization and timed-event storage assumed a strictly positive duration.

## Fix

Timed point events can pass provider sync, storage, and cache reads. Detailed views show their instant and availability omits their busy time. User-created events and time edits still require positive duration.

## How it was found

Dev reconciliation after stricter normalization found three imported events with equal start and end times.

## Prevention

`crates/calendar_events/src/outbound/google/test/points.rs` and `outbound/pg/test/point_events.rs` cover import and querying. `crates/client/cache-turso/tests/shared_conformance/calendar_points.rs` covers cache behavior, and `apps/web/src/features/calendar/hooks/use-event-editor.test.ts` covers point-event edits.

## Prior art

- [#7741](https://github.com/macro-inc/macro/pull/7741): introduced strict event normalization that rejected the imported point events.
