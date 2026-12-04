---
pr: 8569
title: "fix(calendar): answer an RSVP without an address as the copy's inbox"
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
  - "apps/docs/AI/mcp/tools/update-calendar-event.mdx"
  - "apps/web/src/lib/service-clients/service-calendar/generated/schemas/rsvpCalendarEventRequest.ts"
  - "apps/web/src/lib/service-clients/service-calendar/generated/schemas/rsvpCalendarEventRequestRespondingEmail.ts"
  - "apps/web/src/lib/service-clients/service-calendar/openapi.json"
  - "apps/web/src/lib/service-clients/service-cognition/generated/tools/types.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql/generated/graphql.ts"
  - "crates/calendar_events/AGENTS.md"
  - "crates/calendar_events/src/domain/mutations.rs"
  - "crates/calendar_events/src/domain/mutations/test.rs"
  - "crates/calendar_events/src/inbound/mutation_router.rs"
  - "crates/calendar_events/src/inbound/toolset/update_calendar_event.rs"
  - "crates/graphql_calendar/src/mutation/inputs.rs"
  - "packages/sdk-docs/reference/generated/calendar/types.gen/type-aliases/RsvpCalendarEventRequest.md"
  - "packages/sdk/generated/calendar/types.gen.ts"
  - "packages/sdk/specs/calendar.json"
  - "static_assets/schema.graphql"
severity: user-facing
source: backfilled
---

# fix(calendar): answer an RSVP without an address as the copy's inbox

[#8569](https://github.com/macro-inc/macro/pull/8569), merged 2026-10-22.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

An RSVP without `respondingEmail` (the agent's UpdateCalendarEvent sends none) still answered as the first of the requester's inboxes on the guest list, so on a Google copy it could patch another connected inbox's row through this copy's grant. It now answers as the inbox the addressed copy syncs through, matching the web, which after #8556 sends the copy's own `isSelf` row; a delegate, who owns no inbox on the copy, keeps answering as their own inboxes as before. The tool description and the REST and GraphQL `respondingEmail` docs say so, with their generated schemas, SDK types and docs regenerated.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
