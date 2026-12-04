---
pr: 8557
title: "fix(calendar): stop guests without modify rights from changing event details"
date: 2026-10-22
area: "calendar"
crates:
  - "calendar_events"
  - "docs"
  - "graphql_calendar"
  - "sdk"
  - "sdk-docs"
  - "web"
paths:
  - ".sqlx/query-95334b207fad665ea24c0fb939d2d2e5a07fc60882998c178a8071cad66ee81a.json"
  - "apps/docs/AI/mcp/tools/update-calendar-event.mdx"
  - "apps/web/src/features/block-calendar/components/EventComposerSplit.tsx"
  - "apps/web/src/features/calendar-view/components/Page.tsx"
  - "apps/web/src/features/calendar/components/composer/EventForm.test.tsx"
  - "apps/web/src/features/calendar/components/composer/EventForm.tsx"
  - "apps/web/src/features/calendar/components/composer/event-form-model.ts"
  - "apps/web/src/features/calendar/hooks/use-event-editor.test.ts"
  - "apps/web/src/features/calendar/hooks/use-event-editor.ts"
  - "apps/web/src/features/calendar/types.test.ts"
  - "apps/web/src/features/calendar/utils/event-guest-editing.ts"
  - "apps/web/src/features/calendar/utils/event-interaction.ts"
  - "apps/web/src/lib/queries/calendar/mutations.ts"
  - "apps/web/src/lib/service-clients/service-calendar/generated/schemas/calendarMutationErrorCode.ts"
  - "apps/web/src/lib/service-clients/service-calendar/openapi.json"
  - "apps/web/src/lib/service-clients/service-cognition/generated/tools/types.ts"
  - "crates/calendar_events/AGENTS.md"
  - "crates/calendar_events/src/domain/models.rs"
  - "crates/calendar_events/src/domain/mutations.rs"
  - "crates/calendar_events/src/domain/mutations/details.rs"
  - "crates/calendar_events/src/domain/mutations/test.rs"
  - "crates/calendar_events/src/domain/mutations/test/details.rs"
  - "crates/calendar_events/src/domain/mutations/test/invite.rs"
  - "crates/calendar_events/src/domain/ports.rs"
  - "crates/calendar_events/src/domain/service/test.rs"
  - "crates/calendar_events/src/inbound/mutation_router.rs"
  - "crates/calendar_events/src/inbound/mutation_router/test.rs"
  - "crates/calendar_events/src/inbound/toolset.rs"
  - "crates/calendar_events/src/inbound/toolset/update_calendar_event.rs"
  - "crates/calendar_events/src/outbound/calendar_service_mutations.rs"
  - "crates/calendar_events/src/outbound/calendar_service_mutations/test.rs"
  - "crates/calendar_events/src/outbound/pg.rs"
  - "crates/calendar_events/src/outbound/pg/details.rs"
  - "crates/calendar_events/src/outbound/pg/test.rs"
  - "crates/calendar_events/src/outbound/pg/test/details.rs"
  - "crates/graphql_calendar/src/mutation.rs"
  - "crates/graphql_calendar/src/mutation/test.rs"
  - "docs/agent-guide/calendar.md"
  - "packages/sdk-docs/reference/generated/calendar/types.gen/type-aliases/CalendarMutationErrorCode.md"
  - "packages/sdk/generated/calendar/types.gen.ts"
  - "packages/sdk/specs/calendar.json"
severity: user-facing
source: enriched
---

# fix(calendar): stop guests without modify rights from changing event details

[#8557](https://github.com/macro-inc/macro/pull/8557), merged 2026-10-22.

## Symptom

Guests without modify access could edit calendar event details or drag and resize the event. Those edits could only affect their own copy.

## Root cause

The calendar update path checked read-only access and guest removals but did not enforce `viewerCan.editDetails` on changed shared fields.

## Fix

Compare submitted shared details to stored values and reject actual changes for restricted guests. Disable those controls in the composer and grid, while keeping allowed per-attendee changes.

## How it was found

The behavior was observed in development using an attendee account without modify rights.

## Prevention

Add mutation and repository regressions in `calendar_events/src/domain/mutations/test/details.rs` and `outbound/pg/test/details.rs`, and update form and editor tests.

## Prior art

- [#8512](https://github.com/macro-inc/macro/pull/8512): Earlier change to enforce guest invitation capabilities in calendar mutations.
