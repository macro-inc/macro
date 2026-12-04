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
source: backfilled
---

# fix(calendar): stop guests without modify rights from changing event details

[#8557](https://github.com/macro-inc/macro/pull/8557), merged 2026-10-22.

## Symptom

_not recorded_

## Root cause

On dev, a guest whose organizer doesn't let guests modify the event (`viewerCan.editDetails` false, for example Gab on Jacob's Macro All Hands) could still edit the title, time, description, location and recurrence in the composer, press Save, and drag or resize the event on the grid. `update_event` only checked the read-only role and guest removals, so the guest's patch went to Google as is. Google documents that an attendee's edits to shared properties land only on their own copy and are lost when the organizer next changes the event, so Macro would show a change nobody else sees.

## Fix

```
guest saves ──► update_event
                 ├─ capabilities of the addressed copy (stored guest list + policy)
                 ├─ guest without modify? and the patch touches a detail?
                 │     ├─ read stored details (series, or the addressed occurrence)
                 │     ├─ drop details repeated at their stored value
                 │     └─ anything left changes ─► 403 guests_cannot_modify (nothing written)
                 ├─ guest-list additions ─► invite path (unchanged)
                 └─ the rest (reminders, availability) ─► Google
```

Details are the fields Google shares from the organizer's copy: title, description, location, time, recurrence, visibility, conferencing and out-of-office properties. Reminders and availability (`transparency`) stay allowed for every guest because Google keeps them on each attendee's own copy ("private properties" in Google's attendee docs); the guest list keeps its own add-only rule.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/calendar/components/composer/EventForm.test.tsx`
- `apps/web/src/features/calendar/hooks/use-event-editor.test.ts`
- `apps/web/src/features/calendar/types.test.ts`

## Prior art

_not recorded_
