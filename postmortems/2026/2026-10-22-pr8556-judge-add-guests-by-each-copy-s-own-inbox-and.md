---
pr: 8556
title: "fix(calendar): judge Add guests by each copy's own inbox and provider"
date: 2026-10-22
area: "calendar"
crates:
  - "calendar_events"
  - "docs"
  - "email_api_client"
  - "graphql_calendar"
  - "sdk"
  - "sdk-docs"
  - "web"
paths:
  - ".sqlx/query-1e940847546512da10cc8270591d9eb83caba353443c96fcfab9f37f9d33b0aa.json"
  - ".sqlx/query-4bc9261979cc9d7efd0c2caa7a09cbb0748f5386de237ae04df72e73e594995a.json"
  - "apps/docs/AI/mcp/tools/update-calendar-event.mdx"
  - "apps/web/src/lib/service-clients/service-calendar/openapi.json"
  - "apps/web/src/lib/service-clients/service-cognition/generated/tools/types.ts"
  - "crates/calendar_events/AGENTS.md"
  - "crates/calendar_events/src/domain/acting.rs"
  - "crates/calendar_events/src/domain/acting/test.rs"
  - "crates/calendar_events/src/domain/capabilities.rs"
  - "crates/calendar_events/src/domain/capabilities/test.rs"
  - "crates/calendar_events/src/domain/changes.rs"
  - "crates/calendar_events/src/domain/changes/test.rs"
  - "crates/calendar_events/src/domain/models.rs"
  - "crates/calendar_events/src/domain/mutations.rs"
  - "crates/calendar_events/src/domain/mutations/invite.rs"
  - "crates/calendar_events/src/domain/mutations/test.rs"
  - "crates/calendar_events/src/domain/mutations/test/invite.rs"
  - "crates/calendar_events/src/domain/mutations/test/replacement.rs"
  - "crates/calendar_events/src/domain/ports.rs"
  - "crates/calendar_events/src/domain/service.rs"
  - "crates/calendar_events/src/domain/service/test.rs"
  - "crates/calendar_events/src/inbound/mutation_router.rs"
  - "crates/calendar_events/src/inbound/toolset.rs"
  - "crates/calendar_events/src/inbound/toolset/update_calendar_event.rs"
  - "crates/calendar_events/src/outbound/google/test.rs"
  - "crates/calendar_events/src/outbound/pg.rs"
  - "crates/calendar_events/src/outbound/pg/changes.rs"
  - "crates/email_api_client/src/outbound/outlook/calendar.rs"
  - "crates/email_api_client/src/outbound/outlook/calendar/invite.rs"
  - "crates/email_api_client/src/outbound/outlook/calendar/test.rs"
  - "crates/graphql_calendar/src/mutation.rs"
  - "docs/agent-guide/calendar.md"
  - "packages/sdk-docs/reference/generated/calendar/types.gen/type-aliases/InviteCalendarEventGuestsErrors.md"
  - "packages/sdk/generated/calendar/types.gen.ts"
  - "packages/sdk/specs/calendar.json"
severity: user-facing
source: enriched
---

# fix(calendar): judge Add guests by each copy's own inbox and provider

[#8556](https://github.com/macro-inc/macro/pull/8556), merged 2026-10-22.

## Symptom

A guest copy of a calendar event could offer Add guests, and attempting it on an Outlook copy could fail.

## Root cause

`ViewerCapabilities` treated any owned inbox as the organizer instead of using the copy's inbox. Capabilities did not account for provider limits, and the Outlook adapter rejected all additions.

## Fix

`ActorInboxes` and mutation targets use the copy's source inbox and provider. Outlook guests cannot add attendees, while the Outlook organizer path writes the full attendee list with the current event version.

## How it was found

Dev testing reproduced the wrong action on a guest copy and the provider's rejection.

## Prevention

`crates/calendar_events/src/domain/capabilities/test.rs` and `domain/mutations/test/invite.rs` cover copy-level capabilities and invites. `crates/email_api_client/src/outbound/outlook/calendar/test.rs` covers the Outlook write.

## Prior art

- [#8512](https://github.com/macro-inc/macro/pull/8512): implemented adding guests with a full attendee write.
