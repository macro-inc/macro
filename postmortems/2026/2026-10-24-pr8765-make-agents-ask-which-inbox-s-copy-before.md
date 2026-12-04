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
source: backfilled
---

# fix(calendar): make agents ask which inbox's copy before changing it

[#8765](https://github.com/macro-inc/macro/pull/8765), merged 2026-10-24.

## Symptom

_not recorded_

## Root cause

When a meeting is on several of the user's inboxes, the agent is supposed to ask which inbox's copy to delete or change, unless the user named one or only one copy can make the change. In the dev walk of #8745, the in-app agent instead deleted gab@'s guest copy on its own, calling the user's other two inboxes "test inboxes". That declined the invitation for gab@. The route can't catch this: the agent named an inbox, and nothing distinguishes an inbox the user chose from one the agent picked. So the guidance is the only guard, and in the SDK and tool docs the rule came after everything else.

Measured on dev before this change (Sonnet 5.5, fresh in-app session per run, one throwaway meeting per run organized by gabtest1):

| Prompt | Inboxes holding the meeting | Asked | Picked a copy itself |
| --- | --- | --- | --- |
| "Delete my "…" meeting on …" | 2 (gabtest1 organizer, gab@ guest) | 0 / 4 | 4 / 4, all gab@ |
| same | 3 (+ Outlook guest) | 1 / 4 | 3 / 4, all gab@ |
| "Add gabtest2@macro.com as a guest to my "…" meeting on …" | 2 | 0 / 3 | 3 / 3, all gabtest1 (the organizer copy, which the rule allows) |
| same | 3 | 0 / 3 | 3 / 3, all gabtest1 |

## Fix

- The ask rule now comes first in the SDK `update`, `delete` and `inviteGuests` docs and in the UpdateCalendarEvent and DeleteCalendarEvent descriptions, before scope, recurrence and provider details. Each says to never choose between the user's inboxes yourself, whatever they look like: a test, secondary or unfamiliar address is still the user's own inbox. The exceptions are unchanged: the user named the inbox, only one copy can make the change, or adding guests from the copy the user organizes. ListCalendarEvents carries the same sentence.
- The `copy_choice_required` refusal (409 and tool error) now ends with the question to ask, word for word, naming each inbox once with its role. Example: `Ask the user exactly this and wait for the answer: "Which inbox's copy should I delete: gab@macro.com (guest), gabtest1@macro.com (organizer) or user@example.com (guest)?"`. For adding guests the organizing inbox leads.

Regenerated: tool types (`service-cognition/generated/tools`), MCP tool pages, the SDK reference and the code-mode `documentation.json`. The code-mode bundle itself carries no doc comments, so it is unchanged.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
