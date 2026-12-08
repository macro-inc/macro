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
source: enriched
---

# fix(calendar): put the ask-which-copy rule in the calendar overview agents always get

[#8768](https://github.com/macro-inc/macro/pull/8768), merged 2026-10-24.

## Symptom

Calendar agents sometimes chose an inbox's copy of a meeting without asking, even after the SDK method guidance was updated.

## Root cause

`select_documentation` capped the injected docs, so calendar turns often received the `CalendarNamespace` overview without the `CalendarEvent` method rules.

## Fix

The SDK adds the selection rule to the `CalendarNamespace` overview and `occurrences` documentation. The regenerated code-mode docs expose the rule before the agent has to look up a specific method.

## How it was found

Development runs showed the remaining incorrect selections occurred when the agent never loaded the method documentation.

## Prevention

No new regression test added.

## Prior art

- [#8765](https://github.com/macro-inc/macro/pull/8765): Added the rule to the calendar mutation method documentation.
