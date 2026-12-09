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
source: enriched
---

# fix(calendar): occurrence scoping for AI-tool and API event updates

[#5728](https://github.com/macro-inc/macro/pull/5728), merged 2026-08-18.

## Symptom

An AI request to edit one recurring calendar occurrence could change the entire series.

## Root cause

The calendar update path lacked an explicit occurrence scope and patched the provider's series master.

## Fix

Require `all` or `this_event` in the tool and accept optional scope and recurrence ID in the HTTP route. Resolve single occurrences by original start time, patch the provider exception, and refresh local series state when the occurrence has disappeared.

## How it was found

_not recorded_

## Prevention

Tests under `crates/calendar_events/src/` cover mutation behavior, router and tool input, provider instance updates, and missing occurrence handling.

## Prior art

- [#5533](https://github.com/macro-inc/macro/pull/5533): Established per-occurrence RSVP scope and the same provider targeting primitive.
