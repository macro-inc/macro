---
pr: 9264
title: "fix(calendar): say whose calendar a search row is on"
date: 2026-10-31
area: "calendar"
crates:
  - "ai_tools"
  - "calendar_events"
  - "docs"
  - "document_storage_service"
  - "models_search"
  - "sdk"
  - "sdk-docs"
  - "search_service"
  - "web"
paths:
  - ".sqlx/query-6cb8618f8f79bc91a9b93ebcff8ed02a8ee1edb43db4117d2ee7e199745c5197.json"
  - "apps/docs/AI/mcp/tools/name-search.mdx"
  - "apps/web/src/lib/service-clients/service-cognition/generated/tools/schemas.ts"
  - "apps/web/src/lib/service-clients/service-cognition/generated/tools/types.ts"
  - "apps/web/src/lib/service-clients/service-search/generated/models/calendarEventMetadata.ts"
  - "apps/web/src/lib/service-clients/service-search/generated/models/calendarEventMetadataCalendarName.ts"
  - "apps/web/src/lib/service-clients/service-search/generated/models/calendarEventMetadataContributesToAvailability.ts"
  - "apps/web/src/lib/service-clients/service-search/generated/models/calendarEventMetadataInbox.ts"
  - "apps/web/src/lib/service-clients/service-search/generated/models/calendarEventMetadataRole.ts"
  - "apps/web/src/lib/service-clients/service-search/generated/models/calendarEventOrganizer.ts"
  - "apps/web/src/lib/service-clients/service-search/generated/models/calendarEventSearchRole.ts"
  - "apps/web/src/lib/service-clients/service-search/generated/models/index.ts"
  - "apps/web/src/lib/service-clients/service-search/openapi.json"
  - "crates/ai_tools/src/search/search_service/name.rs"
  - "crates/ai_tools/src/search/search_service/types.rs"
  - "crates/ai_tools/src/search/search_service/types/test.rs"
  - "crates/calendar_events/AGENTS.md"
  - "crates/calendar_events/src/domain/capabilities.rs"
  - "crates/calendar_events/src/domain/labels.rs"
  - "crates/calendar_events/src/domain/labels/test.rs"
  - "crates/calendar_events/src/domain/mod.rs"
  - "crates/calendar_events/src/domain/mutations/test.rs"
  - "crates/calendar_events/src/domain/ports.rs"
  - "crates/calendar_events/src/domain/service.rs"
  - "crates/calendar_events/src/domain/service/test.rs"
  - "crates/calendar_events/src/inbound/toolset.rs"
  - "crates/calendar_events/src/inbound/toolset/read_calendar_event.rs"
  - "crates/calendar_events/src/outbound/pg.rs"
  - "crates/calendar_events/src/outbound/pg/test.rs"
  - "crates/calendar_events/src/outbound/pg/test/event_labels.rs"
  - "crates/models_search/src/calendar_event.rs"
  - "crates/search_service/AGENTS.md"
  - "crates/search_service/src/api/context.rs"
  - "crates/search_service/src/api/search/calendar_event.rs"
  - "crates/search_service/src/api/search/calendar_event/test.rs"
  - "packages/sdk-docs/reference/generated/search/types.gen/README.md"
  - "packages/sdk-docs/reference/generated/search/types.gen/type-aliases/CalendarEventMetadata.md"
  - "packages/sdk-docs/reference/generated/search/types.gen/type-aliases/CalendarEventOrganizer.md"
  - "packages/sdk-docs/reference/generated/search/types.gen/type-aliases/CalendarEventSearchRole.md"
  - "packages/sdk/AGENTS.md"
  - "packages/sdk/generated/search/index.ts"
  - "packages/sdk/generated/search/types.gen.ts"
  - "packages/sdk/specs/search.json"
  - "services/document_storage_service/src/api/context.rs"
severity: user-facing
source: enriched
---

# fix(calendar): say whose calendar a search row is on

[#9264](https://github.com/macro-inc/macro/pull/9264), merged 2026-10-31.

## Symptom

Agent answers based on calendar name search could attribute a shared event or holiday to the wrong person.

## Root cause

Search rows lacked calendar identity, availability, and role. Matching the caller's inbox link did not show whether an event was on their own calendar.

## Fix

Add calendar metadata to search results and surface it in the `NameSearch` summary. Use the calendar domain labels to describe the result's calendar and role.

## How it was found

Repeated agent answers against a fixture reproduced ownership mistakes on the existing search rows.

## Prevention

`crates/search_service/src/api/search/calendar_event/test.rs`, `crates/calendar_events/src/domain/labels/test.rs`, and `crates/ai_tools/src/search/search_service/types/test.rs` cover metadata and rendering.

## Prior art

- [#9254](https://github.com/macro-inc/macro/pull/9254): It addressed calendar attribution on occurrence reads.
- [#9258](https://github.com/macro-inc/macro/pull/9258): It refined the same occurrence metadata on the separate read path.
