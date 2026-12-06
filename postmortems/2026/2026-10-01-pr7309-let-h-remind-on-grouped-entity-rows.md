---
pr: 7309
title: "fix(web): let H remind on grouped entity rows"
date: 2026-10-01
area: "web"
crates:
  - "web"
paths:
  - "apps/web/src/components/list/use-list-interactions.test.ts"
  - "apps/web/src/components/list/use-list-interactions.ts"
  - "apps/web/src/features/channels-view/components/rail/ChannelsRail.tsx"
  - "apps/web/src/features/next-soup/actions/use-entity-action-hotkeys.ts"
  - "apps/web/src/features/next-soup/soup-view/use-soup-navigation-hotkeys.test.ts"
  - "apps/web/src/features/next-soup/soup-view/use-soup-navigation-hotkeys.ts"
  - "apps/web/src/features/projects/views/projects-collection.tsx"
  - "apps/web/src/features/tasks-view/components/task-list/TaskList.tsx"
  - "apps/web/src/lib/core/hotkey/tokens.ts"
  - "docs/AGENT_GUIDE/tasks.md"
severity: user-facing
source: enriched
---

# fix(web): let H remind on grouped entity rows

[#7309](https://github.com/macro-inc/macro/pull/7309), merged 2026-10-01.

## Symptom

Pressing H on an entity inside an expanded group collapsed the group instead of opening the entity's reminder action.

## Root cause

List navigation bound H and Left Arrow to the same collapse handler, so it consumed H before the row action.

## Fix

`use-list-interactions.ts` and `use-soup-navigation-hotkeys.ts` reserve H collapse for structural headers and preserve Left Arrow parent collapse. On an entity row, H can reach the reminder action.

## How it was found

_not recorded_

## Prevention

`use-list-interactions.test.ts` and `use-soup-navigation-hotkeys.test.ts` check H on entity rows and headers and preserve Left Arrow collapse.

## Prior art

None found.
