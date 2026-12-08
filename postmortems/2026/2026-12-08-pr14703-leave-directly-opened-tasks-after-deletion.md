---
pr: 14703
title: "fix(tasks): leave directly opened tasks after deletion"
date: 2026-12-08
area: "tasks"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/split-layout/tests/leave-deleted-entry.test.ts"
  - "apps/web/src/features/next-soup/actions/make-delete-action.ts"
  - "apps/web/src/features/tasks-view/components/TasksDetailView.tsx"
  - "apps/web/src/features/tasks-view/leave-deleted-tasks.ts"
  - "apps/web/src/features/tasks-view/route-views.tsx"
  - "docs/agent-guide/tasks.md"
severity: user-facing
source: written
---

# fix(tasks): leave directly opened tasks after deletion

[#14703](https://github.com/macro-inc/macro/pull/14703).

## Symptom

Header Delete of a directly opened task allowed browser Forward to reopen it.
Deleting its row from another split left the deleted task visible with failed properties.

## Root cause

The task header's no-history list fallback pushed a new browser entry instead
of replacing the deleted one. Row deletion only pruned history, which cannot
remove a pane's sole entry without choosing a destination.

## Fix

Use the existing leave-after-delete helper for visible Tasks, project-task, and time-view task
routes before pruning. Close an empty-history pane beside others, or replace
its sole entry with its parent list or project detail. Document behavior and the
shared deletion helper contract stay unchanged.

## How it was found

Direct-route header and other-split row deletion were reproduced in the deployed
app and checked after three seconds and browser history traversal.

## Prevention

Real-router regressions cover direct Tasks, My week, Team, and project-task entries in lone
and paired panes, browser Back/Forward, and preserving earlier surviving tasks.
Six cases fail with pruning alone; two project-task cases fail without its route coverage.

## Prior art

- [#14567](https://github.com/macro-inc/macro/pull/14567): leave the deleted detail before pruning, closing an empty-history split beside siblings.
- [#14589](https://github.com/macro-inc/macro/pull/14589): match task identity in route leaves and wait for pending navigation.
- [#14654](https://github.com/macro-inc/macro/pull/14654): time-view task history uses the shared tasks-time-task leaf.
- [#14436](https://github.com/macro-inc/macro/pull/14436): browser entries can outlive the pane entries that originally showed an item.
