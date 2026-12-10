---
pr: 557
title: "fix(calendar): show Google Calendar event and modern calendar colors"
date: "2026-12-10"
area: "calendar"
crates:
  - "cache_turso"
  - "calendar_events"
  - "calendar_scheduling"
  - "complete_graph"
  - "docs"
  - "email_api_client"
  - "graphql_calendar"
  - "macro_db_client"
  - "sdk"
  - "soup_sync_stream"
  - "web"
paths:
  - ".sqlx/query-0efdfbbbe0463c87f0621437f8bfc99969d58d1d8e41931f8d8dd38123e6a839.json"
  - ".sqlx/query-1900a7eec816d665605fdbe6449a37e9bd84224af4cd66485300ca8755b8d8b8.json"
  - ".sqlx/query-1cb54d3ee7aa594ee0cea0fc19a9d1fecfaabc0e72b75c5551ab59ae4e4d773b.json"
  - ".sqlx/query-342da771a586c857d2d283f12c8d12c32cbee72c18f0346d02f0bf1618e4c1.json"
  - ".sqlx/query-5838396330564d82e5444ea38f9758089bbef3ff4265ccc729494fd3b61a3011.json"
  - ".sqlx/query-92b7c57bb668d0a2c91c8146a671b9f06a4fcefda6b0737551ea4a26923aa43b.json"
  - ".sqlx/query-9aa2414ed7188ba2cc1c14f47d66a687f82ef4ab4454b91ae3da8206c4bafa6f.json"
  - ".sqlx/query-b4a21940d097ed5ee1f8defb878868cd0005320a0724862396738a412b78644f.json"
  - ".sqlx/query-db08ae7462bdb8f159c9db1859b3bb05a9f9ec852dc94ac688cc60c868c3ab8b.json"
  - ".sqlx/query-f82ca69a93a6f2aa7cd649e1c758d981ec95e750a76e43dc3d3c1d489fb7308b.json"
  - ".sqlx/query-ff9bcfbcaec63152ebf7a9f810a6238e0cb828bf85f032936687a7e0227b1a24.json"
  - "apps/docs/product/calendar.mdx"
  - "apps/web/src/features/calendar-view/components/CalendarSearch.tsx"
  - "apps/web/src/features/calendar-view/components/PhoneMonthEvent.tsx"
  - "apps/web/src/features/calendar-view/components/month/MonthGrid.tsx"
  - "apps/web/src/features/calendar/components/CalendarGrid.tsx"
  - "apps/web/src/features/calendar/components/EventDetails.tsx"
  - "apps/web/src/features/calendar/components/agenda/AgendaEventRow.tsx"
  - "apps/web/src/features/calendar/core/calendar-color.test.ts"
  - "apps/web/src/features/calendar/core/calendar-color.ts"
  - "apps/web/src/features/calendar/hooks/use-calendar-color.test.tsx"
  - "apps/web/src/features/calendar/hooks/use-calendar-occurrence-data.test.tsx"
  - "apps/web/src/features/calendar/hooks/use-calendar-sources.ts"
  - "apps/web/src/features/calendar/primitives/mini-month-markers.ts"
  - "apps/web/src/features/calendar/types.test.ts"
  - "apps/web/src/features/calendar/types.ts"
  - "apps/web/src/features/meetings/queries/upcoming-calendar-events.test.ts"
  - "apps/web/src/features/meetings/queries/upcoming-calendar-events.ts"
  - "apps/web/src/lib/queries/calendar/graphql/map.ts"
  - "apps/web/src/lib/queries/calendar/graphql/mutations.ts"
  - "apps/web/src/lib/queries/calendar/graphql/optimistic.ts"
  - "apps/web/src/lib/queries/calendar/graphql/tests/fixtures.ts"
  - "apps/web/src/lib/queries/calendar/graphql/tests/map.test.ts"
  - "apps/web/src/lib/service-clients/service-calendar/generated/schemas/calendarEvent.ts"
  - "apps/web/src/lib/service-clients/service-calendar/generated/schemas/calendarEventColorId.ts"
  - "apps/web/src/lib/service-clients/service-calendar/generated/schemas/calendarEventSourceContent.ts"
  - "apps/web/src/lib/service-clients/service-calendar/generated/schemas/calendarEventSourceContentColorId.ts"
  - "apps/web/src/lib/service-clients/service-calendar/generated/schemas/index.ts"
  - "apps/web/src/lib/service-clients/service-calendar/openapi.json"
  - "apps/web/src/lib/service-clients/service-email/generated/schemas/calendarEvent.ts"
  - "apps/web/src/lib/service-clients/service-email/generated/schemas/calendarEventColorId.ts"
  - "apps/web/src/lib/service-clients/service-email/generated/schemas/calendarEventSourceContent.ts"
  - "apps/web/src/lib/service-clients/service-email/generated/schemas/calendarEventSourceContentColorId.ts"
  - "apps/web/src/lib/service-clients/service-email/generated/schemas/index.ts"
  - "apps/web/src/lib/service-clients/service-email/openapi.json"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/calendarEvent.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/calendarEventColorId.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/calendarEventSourceContent.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/calendarEventSourceContentColorId.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/index.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/zod.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql/calendar.graphql"
  - "apps/web/src/lib/service-clients/service-storage/graphql/generated/graphql.ts"
  - "apps/web/src/lib/service-clients/service-storage/openapi.json"
  - "crates/calendar/calendar_events/core/src/capabilities/test.rs"
  - "crates/calendar/calendar_events/core/src/changes/test.rs"
  - "crates/calendar/calendar_events/core/src/invitations/test.rs"
  - "crates/calendar/calendar_events/core/src/meeting_links/test.rs"
  - "crates/calendar/calendar_events/core/src/models.rs"
  - "crates/calendar/calendar_events/core/src/models/test.rs"
  - "crates/calendar/calendar_events/core/src/mutations/test.rs"
  - "crates/calendar/calendar_events/core/src/service/test.rs"
  - "crates/calendar/calendar_events/core/src/team/service/test.rs"
  - "crates/calendar/calendar_events/core/src/team_availability/test.rs"
  - "crates/calendar/calendar_events/inbound/src/toolset/test.rs"
  - "crates/calendar/calendar_events/outbound/src/google.rs"
  - "crates/calendar/calendar_events/outbound/src/google/test.rs"
  - "crates/calendar/calendar_events/outbound/src/pg.rs"
  - "crates/calendar/calendar_events/outbound/src/pg/changes.rs"
  - "crates/calendar/calendar_events/outbound/src/pg/invitations.rs"
  - "crates/calendar/calendar_events/outbound/src/pg/outlook.rs"
  - "crates/calendar/calendar_events/outbound/src/pg/source_access.rs"
  - "crates/calendar/calendar_events/outbound/src/pg/test.rs"
  - "crates/calendar/calendar_events/outbound/src/pg/test/changes.rs"
  - "crates/calendar/calendar_events/outbound/src/pg/test/details.rs"
  - "crates/calendar/calendar_events/outbound/src/pg/test/invitations.rs"
  - "crates/calendar/calendar_events/outbound/src/pg/test/mention_join_link.rs"
  - "crates/calendar/calendar_events/outbound/src/pg/test/nul_characters.rs"
  - "crates/calendar/calendar_events/outbound/src/pg/test/outlook.rs"
  - "crates/calendar/calendar_events/outbound/src/pg/test/point_events.rs"
  - "crates/calendar/calendar_events/outbound/src/pg/test/snapshot_coverage.rs"
  - "crates/calendar/calendar_events/outbound/src/pg/test/team_refresh.rs"
  - "crates/calendar/calendar_scheduling/outbound/src/macro_services/test.rs"
  - "crates/email/email_api_client/outbound/src/outlook/calendar/normalize.rs"
  - "crates/graphql/complete_graph/src/schema/test/calendar.rs"
  - "crates/graphql/graphql_calendar/src/objects.rs"
  - "crates/graphql/graphql_calendar/src/objects/test.rs"
  - "crates/graphql/graphql_calendar/src/test_fixtures.rs"
  - "crates/graphql/soup_sync_stream/src/catalog/test/client_queries.json"
  - "crates/local_cache/cache_turso/src/storage/record_batch/test.rs"
  - "crates/macro_db/macro_db_client/migrations/20261209234648_calendar_event_color_id.sql"
  - "docs/agent-guide/calendar.md"
  - "packages/sdk/generated/calendar/types.gen.ts"
  - "packages/sdk/generated/email/types.gen.ts"
  - "packages/sdk/generated/storage/types.gen.ts"
  - "packages/sdk/specs/calendar.json"
  - "packages/sdk/specs/email.json"
  - "packages/sdk/specs/storage.json"
  - "static_assets/schema.graphql"
severity: user-facing
source: written
---

# fix(calendar): show Google Calendar event and modern calendar colors

[#557](https://github.com/macro-inc/macro-internal/pull/557).

## Symptom

Events colored individually in Google Calendar all rendered in the calendar's single color in Macro, while Google calendars themselves showed pale classic swatches (for example pale cyan `#9fe1e7`) and shifted event chip fills instead of Google Calendar's modern colors (such as Peacock `#039be5`).

## Root cause

1. `GoogleEvent` in `crates/calendar/calendar_events/outbound/src/google.rs` did not deserialize `colorId`, `calendar_events` / `calendar_event_sources` / `calendar_event_overrides` had no `color_id` column, and every web calendar surface colored events solely from `event.calendar`.
2. Google's `calendarList.backgroundColor` returns Google's 24 classic pastel hexes rather than Google Calendar's default modern palette; sync stored that hex verbatim and `.calendar-shell` clamped non-picked provider fills in OKLCH lightness and chroma.

## Fix

Added nullable `color_id` columns across `calendar_events`, `calendar_event_sources`, and `calendar_event_overrides`, parsed event and exception `colorId` in the Google adapter (using `""` on an override when an exception clears a series `colorId`), bumped `GOOGLE_SNAPSHOT_NORMALIZATION_VERSION` to `2` so already-connected Google calendars refresh existing event colors without reconnecting, and exposed `colorId` and `overrideColorId` through GraphQL and `CalendarOccurrenceItemFields`. On the web client, mapped Google's 24 classic `calendarList.backgroundColor` values to Google Calendar's modern palette at display time and applied event `colorId` ahead of picked and provider calendar colors with contrast-matched text ink across all calendar and meeting views.

## How it was found

A user report noted that per-event colors and calendar colors in Macro did not match Google Calendar; code inspection and live Google Calendar verification confirmed both causes.

## Prevention

Added Rust unit and Postgres integration tests (`calendar_events_core::models::test`, `calendar_events_outbound::google::test`, `calendar_events_outbound::pg::test`, `graphql_calendar::objects::test`), `cache_turso` selection cost tests, and web unit tests (`calendar-color.test.ts`, `use-calendar-color.test.tsx`, `types.test.ts`, `graphql/tests/map.test.ts`, `upcoming-calendar-events.test.ts`) covering Google event and exception `colorId` precedence, classic-to-modern calendar color mapping, and snapshot refresh behavior.

## Prior art

- [#13209](https://github.com/macro-inc/macro/pull/13209): Filled events directly with picked calendar colors and relative-luminance contrast ink in `calendar.css` and `calendarEventColorStyle`.
- [#5999](https://github.com/macro-inc/macro/pull/5999): Synced Google `eventType` with existing-event backfill and safe unknown-value handling.
- [#6405](https://github.com/macro-inc/macro/pull/6405): Overlaid single-occurrence exception content onto both `CalendarEvent` and its `sources` copies via `apply_occurrence_content` and `GraphqlCalendarOccurrence`.
- [#8632](https://github.com/macro-inc/macro/pull/8632): Relied on `readViewportItems` refetching older cached weeks when `CalendarOccurrenceItemFields` adds new fields.
- [#6256](https://github.com/macro-inc/macro/pull/6256): Folded multi-calendar copies of a meeting into one displayed `CalendarEvent` reading its primary visible source copy first.
