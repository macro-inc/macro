---
pr: 13446
title: "fix(tasks): whole days as calendar days for agents, imports and the SDK"
date: 2026-12-04
area: "tasks"
crates:
  - "agent_harness_service"
  - "ai_tools"
  - "import"
  - "properties"
  - "sdk"
  - "sdk-mcp"
  - "task_date_firings"
  - "web"
paths:
  - ".github/workspace-dep-closures.json"
  - ".sqlx/query-21501edb8d492abcc1dcfed4a3d3bcb72b46f9d2b3ca8ed5b0037a73e8d88607.json"
  - ".sqlx/query-ff574a14d9b75986427060d5361185fd2b048f608c8ce997d496a327c228be4c.json"
  - "Cargo.lock"
  - "apps/web/src/lib/service-clients/service-cognition/generated/tools/types.ts"
  - "crates/ai_tools/src/build_context.rs"
  - "crates/ai_tools/src/tool_context.rs"
  - "crates/import/AGENTS.md"
  - "crates/import/src/outbound/document_properties.rs"
  - "crates/import/src/outbound/document_properties/test.rs"
  - "crates/properties/AGENTS.md"
  - "crates/properties/Cargo.toml"
  - "crates/properties/src/domain/ports.rs"
  - "crates/properties/src/inbound/toolset.rs"
  - "crates/properties/src/inbound/toolset/set_entity_property.rs"
  - "crates/properties/src/inbound/toolset/test.rs"
  - "crates/properties/src/outbound.rs"
  - "crates/properties/src/outbound/whole_day_dates.rs"
  - "crates/properties/src/outbound/whole_day_dates/test.rs"
  - "crates/task_date_firings/AGENTS.md"
  - "crates/task_date_firings/src/domain/models.rs"
  - "crates/task_date_firings/src/domain/models/test.rs"
  - "crates/task_date_firings/src/domain/ports.rs"
  - "crates/task_date_firings/src/domain/sweep.rs"
  - "crates/task_date_firings/src/domain/sweep/test.rs"
  - "crates/task_date_firings/src/domain/test_support.rs"
  - "crates/task_date_firings/src/outbound/pg_firing_repo.rs"
  - "crates/task_date_firings/src/outbound/pg_firing_repo/test.rs"
  - "docs/agent-guide/tasks.md"
  - "packages/sdk-mcp/src/__snapshots__/tools.entity.json"
  - "packages/sdk-mcp/src/__snapshots__/tools.method.json"
  - "packages/sdk/AGENTS.md"
  - "packages/sdk/src/entities/tasks/namespace.ts"
  - "packages/sdk/src/entities/tasks/task.ts"
  - "packages/sdk/tests/tasks.test.ts"
  - "services/agent_harness_service/src/cognition/server.rs"
  - "services/agent_harness_service/src/scheduling.rs"
  - "postmortems/2026/2026-12-04-pr13446-whole-days-as-calendar-days-for-agents-imports-and-the-sdk.md"
severity: user-facing
source: written
---

# fix(tasks): whole days as calendar days for agents, imports and the SDK

[#13446](https://github.com/macro-inc/macro/pull/13446), merged 2026-12-04.

## Symptom

A task date without a time could show or fire a day early for people west of UTC. "Task is due" routines fired at 9:00 on the day before, and whole days written by agents, SDK scripts and imports did not always land on the day #13410's readers expect.

## Root cause

#13410 made readers treat 00:00 UTC of a date as that calendar day, but nothing else wrote or fired by that rule. `SetEntityProperty`'s `date_value` description never said what a whole day is, so agents wrote midnight in UTC or in the user's offset. `tasks.create` took only a `Date`. Imports passed a bare `YYYY-MM-DD` through `dateparser`, which gives it the import's time of day. `task_date_firings` fired at 9:00 on the day the stored instant falls on in the owner's zone, which for 00:00 UTC is the previous day west of UTC.

## Fix

A per-user rollout port, `WholeDayDates`, backed by the `enable-whole-day-dates` flag. With it on, `SetEntityProperty` and imports store a whole day at 00:00 UTC of the written date, and the sweep fires a stored day at 9:00 on its UTC date in the owner's zone. The SDK takes a `'YYYY-MM-DD'` string. A firing keeps the moment it was woken for across retries: the claim reports a retry, and a late first attempt pins its moment before the handler runs. A flag change between attempts can therefore not fire a routine twice under two ids. A retry still works its moment out from the owner's current zone, so a zone change between attempts can move it.

## How it was found

A report that a date without a time showed a day early in other time zones, then code reading of every writer and the firing sweep after #13410. Review of the sweep found the double firing on a flag change between an attempt and its retry.

## Prevention

Tests that fail without the change: `properties` toolset and `whole_day_dates` tests, `import` `document_properties` tests, `task_date_firings` model, sweep and `pg_firing_repo` tests (rollout flipped either way, retry, pin, lease takeover), and `packages/sdk/tests/tasks.test.ts`. A residual is stated in `crates/task_date_firings/AGENTS.md`: a row put back before its handler ran keeps a moment planned before the flag changed.

## Prior art

- [#13410](https://github.com/macro-inc/macro/pull/13410) postmortems/2026/2026-12-03-pr13410-read-whole-day-dates-as-one-calendar-day-for.md: readers settled on 00:00 UTC as the whole-day convention; writers and the firing sweep had to follow it.
- [#9186](https://github.com/macro-inc/macro/pull/9186) postmortems/2026/2026-11-04-pr9186-give-agents-the-current-date-so-date-chips-read.md: a chip read a whole day as the UTC-midnight instant and showed the previous day in some zones.
- [#11885](https://github.com/macro-inc/macro/pull/11885) postmortems/2026/2026-11-23-pr11885-tell-agents-a-task-time-is-in-the-person-s-time.md: tool and SDK descriptions tied timed dates to the person's zone but said nothing of whole days.
- Pattern: a whole-day sentinel handled as an instant (#9186, #13410, this PR).
