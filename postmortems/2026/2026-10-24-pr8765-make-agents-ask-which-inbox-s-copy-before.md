---
pr: 8765
title: "fix(calendar): make agents ask which inbox's copy before changing it"
date: 2026-10-24
area: "calendar"
crates:
  - "agent_code_mode"
  - "calendar_events"
  - "docs"
  - "sdk"
  - "sdk-docs"
  - "web"
paths:
  - "apps/docs/AI/mcp/tools/delete-calendar-event.mdx"
  - "apps/docs/AI/mcp/tools/list-calendar-events.mdx"
  - "apps/docs/AI/mcp/tools/update-calendar-event.mdx"
  - "apps/web/src/lib/service-clients/service-cognition/generated/tools/types.ts"
  - "crates/agent_code_mode/src/domain/documentation.json"
  - "crates/calendar_events/AGENTS.md"
  - "crates/calendar_events/src/domain/copies.rs"
  - "crates/calendar_events/src/domain/copies/test.rs"
  - "crates/calendar_events/src/inbound/mutation_router.rs"
  - "crates/calendar_events/src/inbound/toolset/delete_calendar_event.rs"
  - "crates/calendar_events/src/inbound/toolset/list_calendar_events.rs"
  - "crates/calendar_events/src/inbound/toolset/test/copies.rs"
  - "crates/calendar_events/src/inbound/toolset/update_calendar_event.rs"
  - "packages/sdk-docs/reference/src/entities/calendar/event/classes/CalendarEvent.md"
  - "packages/sdk/src/entities/calendar/event.ts"
severity: user-facing
source: enriched
---

# fix(calendar): make agents ask which inbox's copy before changing it

[#8765](https://github.com/macro-inc/macro/pull/8765), merged 2026-10-24.

## Symptom

An agent could delete a meeting copy from an inbox the user had not selected, declining that inbox's invitation.

## Root cause

The user selection rule was buried after other tool guidance. The route could tell an inbox was specified but could not tell who chose it.

## Fix

Put copy selection first in the SDK guidance and calendar tool descriptions. Improve ambiguous-copy refusals to identify the copies and the choice the agent should ask for.

## How it was found

Development runs reproduced the agent choosing a copy on its own.

## Prevention

Cover copy choices in `crates/calendar_events/src/domain/copies/test.rs` and `crates/calendar_events/src/inbound/toolset/test/copies.rs`.

## Prior art

None found.
