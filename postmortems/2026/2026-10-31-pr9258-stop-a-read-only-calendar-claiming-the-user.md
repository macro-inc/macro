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
source: backfilled
---

# fix(calendar): stop a read-only calendar claiming the user organizes it

[#9258](https://github.com/macro-inc/macro/pull/9258), merged 2026-10-31.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Microsoft Graph names the mailbox owner as organizer on every event of a read-only calendar such as Outlook's holidays, so `role` and `myRole` said the user organizes those events and an agent could claim a public holiday. An own attendee row marked organizer now counts only on a copy the user can change; on a read-only copy the role is absent rather than `guest`. The check reads `isReadOnly`, not availability, because the copy rules read the role of the copy the user organizes, which can be off availability, and that copy keeps its role when a read-only calendar shows the meeting too, since a writable copy outranks a read-only one as the event's canonical copy.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `packages/sdk/src/entities/calendar/namespace.test.ts`

## Prior art

_not recorded_
