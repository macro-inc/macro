---
pr: 14467
title: "fix(tasks): show the viewer once in assignee filters"
date: 2026-12-07
area: "tasks"
crates:
  - "web"
paths:
  - "apps/web/src/features/tasks-view/AGENTS.md"
  - "apps/web/src/features/tasks-view/filters/task-people-options.tsx"
  - "docs/agent-guide/tasks.md"
  - "apps/web/src/features/tasks-view/filters/task-assignee-selection.ts"
  - "apps/web/src/features/tasks-view/filters/use-task-filters.tsx"
  - "apps/web/src/features/tasks-view/queries/task-query.test.ts"
severity: user-facing
source: written
---

# fix(tasks): show the viewer once in assignee filters

[#14467](https://github.com/macro-inc/macro/pull/14467), opened 2026-12-07; not merged.

## Symptom

The Tasks Assignee filter offered both Me and the viewer's named account.

## Root cause

Tasks prepended a semantic viewer option to the shared picker, which already
included the viewer's account. These options had different IDs, so the shared
picker's exact-ID deduplication could not combine them.

## Fix

Show one Me row in Tasks and recognize both stored self IDs as its selection.
Opening a filter preserves fixed-account saved-view semantics; deselecting Me
removes either or both aliases. Other assignees retain their order and labels.

## How it was found

Reproduced in the deployed dev Tasks filter and inspected the two option IDs.

## Prevention

Regression cases exercise option deduplication, selected-ID projection,
removing both aliases, and retaining existing fixed-account selections.
The duplicate-row test fails with the previous concatenation behavior.
Identity-label search tests preserve name and address-fallback matching after
the self rows are combined.

## Prior art

- [#12340](https://github.com/macro-inc/macro/pull/12340): Explicit viewer options must coexist with roster deduplication and accounts without teams.
- [#11095](https://github.com/macro-inc/macro/pull/11095): Preserve the leading viewer option and people-before-agents order.
- [#2416](https://github.com/macro-inc/macro/pull/2416): Keep viewer handling consistent between desktop and mobile filters.
