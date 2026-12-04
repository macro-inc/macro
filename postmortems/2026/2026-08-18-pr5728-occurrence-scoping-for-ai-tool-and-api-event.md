---
pr: 5728
title: "fix(calendar): occurrence scoping for AI-tool and API event updates"
date: 2026-08-18
area: "calendar"
crates:
  - "calendar_events"
  - "docs"
  - "email_service"
  - "sdk"
  - "web"
paths:
  - "apps/docs/AI/mcp/tools/update-calendar-event.mdx"
  - "apps/web/src/lib/core/component/AI/component/tool/CalendarTools.tsx"
  - "apps/web/src/lib/service-clients/service-cognition/generated/tools/schemas.ts"
  - "apps/web/src/lib/service-clients/service-cognition/generated/tools/types.ts"
  - "apps/web/src/lib/service-clients/service-email/generated/schemas/calendarMutationErrorCode.ts"
  - "apps/web/src/lib/service-clients/service-email/generated/schemas/calendarUpdateScopeParam.ts"
  - "apps/web/src/lib/service-clients/service-email/generated/schemas/index.ts"
  - "apps/web/src/lib/service-clients/service-email/generated/schemas/updateCalendarEventRequest.ts"
  - "apps/web/src/lib/service-clients/service-email/generated/schemas/updateCalendarEventRequestRecurrenceId.ts"
  - "apps/web/src/lib/service-clients/service-email/generated/schemas/updateCalendarEventRequestScope.ts"
  - "apps/web/src/lib/service-clients/service-email/openapi.json"
  - "crates/calendar_events/src/domain/mutations.rs"
  - "crates/calendar_events/src/domain/mutations/test.rs"
  - "crates/calendar_events/src/domain/ports.rs"
  - "crates/calendar_events/src/inbound/mutation_router.rs"
  - "crates/calendar_events/src/inbound/mutation_router/test.rs"
  - "crates/calendar_events/src/inbound/toolset/list_calendar_events.rs"
  - "crates/calendar_events/src/inbound/toolset/mod.rs"
  - "crates/calendar_events/src/inbound/toolset/test.rs"
  - "crates/calendar_events/src/inbound/toolset/update_calendar_event.rs"
  - "crates/calendar_events/src/outbound/email_service_mutations.rs"
  - "crates/calendar_events/src/outbound/email_service_mutations/test.rs"
  - "crates/calendar_events/src/outbound/google.rs"
  - "crates/calendar_events/src/outbound/google/test.rs"
  - "packages/sdk/generated/email/index.ts"
  - "packages/sdk/generated/email/types.gen.ts"
  - "packages/sdk/specs/email.json"
  - "services/email_service/src/api/swagger.rs"
severity: user-facing
source: backfilled
---

# fix(calendar): occurrence scoping for AI-tool and API event updates

[#5728](https://github.com/macro-inc/macro/pull/5728), merged 2026-08-18.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

UpdateCalendarEvent now requires a scope: `this_event` patches one occurrence as a provider exception (resolved by originalStartTime, the same primitive RSVP and delete already use) while `all` edits the series master — so a single-occurrence intent can no longer silently rewrite a whole series. A `this_event` target Google no longer has writes nothing, persists Google's fresh series echo so stale phantom occurrences self-heal out of listings, and surfaces a new `occurrence_not_found` error telling the model to re-list; the HTTP PATCH route gains optional `scope`/`recurrenceId` with unchanged defaults for existing callers.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
