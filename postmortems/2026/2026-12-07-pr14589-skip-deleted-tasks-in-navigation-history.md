---
pr: 14589
title: "fix(tasks): skip deleted tasks in navigation history"
date: 2026-12-07
area: "tasks"
crates:
  - "apps/web"
paths:
  - "apps/web/src/features/next-soup/actions/make-delete-action.ts"
  - "apps/web/src/features/next-soup/actions/make-delete-action.test.ts"
  - "docs/agent-guide/tasks.md"
severity: user-facing
source: written
---

# fix(tasks): skip deleted tasks in navigation history

## Symptom

After opening a task beside the Tasks list, navigating back and deleting its row,
browser Forward reopened the deleted task. The stale entry also survived reload.

## Root cause

Confirmed deletion matched history entries only by their content ID. Desktop
Tasks entries identify the workspace as `tasks`; the displayed task ID lives in
the `tasks-task` or `tasks-project-task` route leaf. Synchronous pruning could
also cancel the caller's navigation away from the deleted item.

## Fix

Keep standalone ID matching and also match task IDs in the two Tasks route
leaves. Let the caller start navigation, wait for it to settle, then prune only
if the same split manager is still active. Confirmed-success bookkeeping and
partial-deletion notifications remain synchronous.

## How it was found

Reproduced on the deployed development build by deleting a throwaway task from
the Tasks list and pressing browser Forward. Code tracing exposed the mismatch
between workspace content identity and task route identity.

## Prevention

The deletion-action tests cover both desktop task routes, standalone entries,
unrelated and malformed routes, pending navigation, manager replacement and
partial success. The three new regression tests fail against the old cleanup.

## Prior art

- [#14519](https://github.com/macro-inc/macro/pull/14519): Mail history needs route-leaf identity and pruning after navigation settles.
- [#14436](https://github.com/macro-inc/macro/pull/14436): Removed split-history entries stay removed across reload.
- [#13759](https://github.com/macro-inc/macro/pull/13759): Split navigation exposes settlement before dependent history operations.
- [#13781](https://github.com/macro-inc/macro/pull/13781): Browser history and pane navigation require coordinated updates.
