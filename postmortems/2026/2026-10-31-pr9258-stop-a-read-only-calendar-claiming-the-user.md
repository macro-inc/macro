---
pr: 9258
title: "fix(calendar): stop a read-only calendar claiming the user organizes it"
date: 2026-10-31
area: "calendar"
crates:
  - "agent_code_mode"
  - "calendar_events"
  - "code_execution"
  - "sdk"
  - "sdk-docs"
  - "web"
paths:
  - "apps/web/src/lib/service-clients/service-cognition/generated/tools/types.ts"
  - "crates/agent_code_mode/src/domain/documentation.json"
  - "crates/calendar_events/AGENTS.md"
  - "crates/calendar_events/src/inbound/toolset.rs"
  - "crates/calendar_events/src/inbound/toolset/list_calendar_events.rs"
  - "crates/calendar_events/src/inbound/toolset/test.rs"
  - "crates/code_execution/src/outbound/deno/sdk.mjs"
  - "packages/sdk-docs/reference/src/entities/calendar/namespace/classes/CalendarNamespace.md"
  - "packages/sdk-docs/reference/src/entities/calendar/namespace/type-aliases/CalendarEventRole.md"
  - "packages/sdk/AGENTS.md"
  - "packages/sdk/src/entities/calendar/namespace.test.ts"
  - "packages/sdk/src/entities/calendar/namespace.ts"
severity: user-facing
source: enriched
---

# fix(calendar): stop a read-only calendar claiming the user organizes it

[#9258](https://github.com/macro-inc/macro/pull/9258), merged 2026-10-31.

## Symptom

Calendar tools could tell an agent that a user organized a read-only event such as a public holiday.

## Root cause

The provider could mark a mailbox owner as organizer on a read-only source. `ToolEventRole` treated that matching attendee as authoritative without checking the copy's access.

## Fix

`toolset.rs` reports an organizer only on a writable copy and omits the role for the read-only organizer case. A writable copy can still represent the meeting when it also appears on a read-only calendar.

## How it was found

_not recorded_

## Prevention

The diff updates `crates/calendar_events/src/inbound/toolset/test.rs` and `packages/sdk/src/entities/calendar/namespace.test.ts` for calendar role handling.

## Prior art

- [#9254](https://github.com/macro-inc/macro/pull/9254): Earlier fix distinguishing calendar access from ownership in agent reads.
