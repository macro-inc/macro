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
source: enriched
---

# fix(calendar): answer an RSVP without an address as the copy's inbox

[#8569](https://github.com/macro-inc/macro/pull/8569), merged 2026-10-22.

## Symptom

An RSVP without a responding address could answer as another linked inbox on the same calendar event.

## Root cause

The RSVP handler picked the first requester inbox among attendees without preferring the inbox for the addressed copy.

## Fix

In `calendar_events/src/domain/mutations.rs`, use the actor through the target copy's email link when the address is omitted. Preserve delegate fallback and update the tool and API descriptions.

## How it was found

_not recorded_

## Prevention

`rsvp_without_an_address_answers_as_the_copys_inbox` in `calendar_events/src/domain/mutations/test.rs` verifies the provider sees the copy's inbox.

## Prior art

- [#8556](https://github.com/macro-inc/macro/pull/8556): Made the web client select the addressed copy's own attendee row.
