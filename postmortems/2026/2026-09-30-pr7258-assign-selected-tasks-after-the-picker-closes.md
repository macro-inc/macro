---
pr: 7258
title: "fix(projects): assign selected tasks after the picker closes"
date: 2026-09-30
area: "projects"
crates:
  - "web"
paths:
  - "apps/web/src/features/projects/views/project-picker.test.tsx"
  - "apps/web/src/features/projects/views/project-picker.tsx"
severity: user-facing
source: backfilled
---

# fix(projects): assign selected tasks after the picker closes

[#7258](https://github.com/macro-inc/macro/pull/7258), merged 2026-09-30.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Selecting several tasks and choosing **Set project** showed "Could not set project" and never sent the `assignInitiativeTasks` GraphQL mutation.

The picker closes before it saves, and the selected task ids live on a Solid `<Show>` that unmounts as soon as the picker closes. The next read of those ids throws (`Attempting to access a stale value from <Show>`), which is not an `Error`, so the toast has no subtext and the assign request is skipped. Assigning a single task from its cell still worked, because that id is not owned by the selection `<Show>`.

The picker now copies the task ids before it closes, then assigns that snapshot.

The same commit is on `whutchinson98/fix-set-task-project`.

## How it was found

_not recorded_

## Prevention

- [x] `bunx vitest run src/features/projects/views/project-picker.test.tsx --project app`
- [x] New case: a `<Show>`-owned selection of two tasks is still passed to `assignTasks` after close, and no failure toast is shown
- [ ] In the Tasks list, select multiple tasks, choose Set project, and confirm the GraphQL `assignInitiativeTasks` mutation succeeds



<div><a href="https://cursor.com/agents/bc-e76ecab9-af05-44ec-8220-140bc2a8a385?cursor_ref=pr_footer&cursor_cta=open_in_web"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-web-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-web-light.png"></picture></a>&nbsp;<a href="https://cursor.com/background-agent?bcId=bc-e76ecab9-af05-44ec-8220-140bc2a8a385&cursor_ref=pr_footer&cursor_cta=open_in_cursor"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-cursor-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-cursor-light.png"></picture></a>&nbsp;</div>

## Prior art

_not recorded_
