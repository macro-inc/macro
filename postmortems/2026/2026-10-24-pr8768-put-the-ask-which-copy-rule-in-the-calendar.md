---
pr: 8768
title: "fix(calendar): put the ask-which-copy rule in the calendar overview agents always get"
date: 2026-10-24
area: "calendar"
crates:
  - "agent_code_mode"
  - "calendar_events"
  - "sdk"
  - "sdk-docs"
paths:
  - "crates/agent_code_mode/src/domain/documentation.json"
  - "crates/calendar_events/AGENTS.md"
  - "packages/sdk-docs/reference/src/entities/calendar/namespace/classes/CalendarNamespace.md"
  - "packages/sdk/AGENTS.md"
  - "packages/sdk/src/entities/calendar/namespace.ts"
severity: user-facing
source: backfilled
---

# fix(calendar): put the ask-which-copy rule in the calendar overview agents always get

[#8768](https://github.com/macro-inc/macro/pull/8768), merged 2026-10-24.

## Symptom

_not recorded_

## Root cause

#8765 put the ask-which-copy rule first in the SDK docs for `CalendarEvent.update`, `inviteGuests` and `delete`. Measured on dev afterwards, delete prompts on a meeting held through two or three of the user's inboxes asked 5 times in 8, up from 1 in 8. Every remaining guess came from a run where the agent never saw that text.

Code mode adds the relevant SDK docs to each agent turn, up to 48 KiB (`agent_code_mode` `select_documentation`). The calendar section is about 78 KB, so turns get only its namespace overview, the `CalendarNamespace` class page. `CalendarEvent`'s method docs reach the agent only when it calls DescribeCodeTools for the `calendar` entity. Split by that call, after #8765:

| Delete runs | Asked | Picked a copy itself |
| --- | --- | --- |
| Loaded the calendar docs | 5 / 5 | 0 / 5 |
| Didn't | 0 / 3 | 3 / 3 |

## Fix

- The `CalendarNamespace` class doc, which code mode puts in every calendar turn, now states the rule:
  - before changing or deleting a meeting held through several inboxes, ask which inbox's copy and pass its `inbox`;
  - never choose between the user's inboxes yourself, whatever they look like;
  - the three exceptions, as before.

  It also links `CalendarEvent.update`, `inviteGuests` and `delete` for what each change does from each copy.
- `occurrences()`, which every calendar program calls to find the meeting, says the same and names the `copy_choice_required` refusal.
- The overview grows from 12.7 KB to 14.1 KB.
- Regenerated the SDK reference and the code-mode `documentation.json`. `packages/sdk/AGENTS.md` gets a gotcha on where agent-facing rules must live.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
