---
pr: 8861
title: "fix(calendar): say a meeting already on the user's calendar can't go on another"
date: 2026-10-26
area: "calendar"
crates:
  - "agent_code_mode"
  - "calendar_events"
  - "docs"
  - "graphql_calendar"
  - "sdk"
  - "sdk-docs"
  - "web"
paths:
  - "apps/docs/AI/mcp/tools/add-shared-calendar-event.mdx"
  - "apps/web/src/lib/service-clients/service-cognition/generated/tools/types.ts"
  - "crates/agent_code_mode/src/domain/documentation.json"
  - "crates/calendar_events/src/inbound/mutation_router.rs"
  - "crates/calendar_events/src/inbound/toolset.rs"
  - "crates/calendar_events/src/inbound/toolset/add_shared_calendar_event.rs"
  - "crates/graphql_calendar/src/mutation.rs"
  - "packages/sdk-docs/reference/src/entities/calendar/event/classes/CalendarEvent.md"
  - "packages/sdk-docs/reference/src/entities/calendar/namespace/classes/CalendarNamespace.md"
  - "packages/sdk-docs/reference/src/entities/email/thread/classes/EmailThread.md"
  - "packages/sdk/src/entities/calendar/event.ts"
  - "packages/sdk/src/entities/calendar/namespace.ts"
  - "packages/sdk/src/entities/email/thread.ts"
severity: user-facing
source: enriched
---

# fix(calendar): say a meeting already on the user's calendar can't go on another

[#8861](https://github.com/macro-inc/macro/pull/8861), merged 2026-10-26.

## Symptom

After the agent's calendar tool refused to add a duplicate meeting, the agent could offer to add it to another calendar even though the server would refuse that too.

## Root cause

The duplicate responses and tool documentation did not explain that the rule applied across the user's calendars.

## Fix

`calendar_events/src/inbound/toolset.rs` and `mutation_router.rs` explain the cross-calendar duplicate rule in their refusal messages. The tool description and generated SDK and code-mode documentation carry the same constraint.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
