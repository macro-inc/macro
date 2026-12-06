---
pr: 7135
title: "fix(tasks): add explicit shared with team opt in toggle"
date: 2026-09-28
area: "tasks"
crates:
  - "web"
paths:
  - "apps/web/src/components/ui/components/EntityComposer.tsx"
  - "apps/web/src/features/block-md/component/ComposeTask.tsx"
  - "apps/web/src/features/block-md/component/TaskDuplicateList.tsx"
  - "apps/web/src/features/block-md/util/taskComposerProperties.ts"
  - "apps/web/src/features/projects/queries/create-project-task.test.ts"
  - "apps/web/src/features/projects/queries/create-project-task.ts"
  - "apps/web/src/lib/core/util/create.ts"
  - "docs/AGENT_GUIDE/tasks.md"
severity: user-facing
source: enriched
---

# fix(tasks): add explicit shared with team opt in toggle

[#7135](https://github.com/macro-inc/macro/pull/7135), merged 2026-09-28.

## Symptom

The task composer did not expose a choice about sharing a new task with the team.

## Root cause

`ComposeTask` did not collect a sharing preference or forward it through the task creation helpers.

## Fix

`ComposeTask.tsx` adds a persisted Shared with Team switch that defaults on. `taskComposerProperties.ts`, `create-project-task.ts`, and `lib/core/util/create.ts` pass the chosen value through to task creation.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/projects/queries/create-project-task.test.ts` checks that project task creation forwards an explicit false sharing choice.

## Prior art

None found.
