---
pr: 14654
title: "fix(tasks): skip deleted tasks opened from time views"
date: 2026-12-08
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

# fix(tasks): skip deleted tasks opened from time views

[#14654](https://github.com/macro-inc/macro/pull/14654), not yet merged.

## Symptom

Opening a task from My week, then deleting it from a Tasks row, left Back and
Forward able to reopen the deleted task. The direct Team task route had the same
history behavior.

## Root cause

Task workspace history stores `tasks` as the content ID. Confirmed row deletion
matched task IDs in the `tasks-task` and `tasks-project-task` route leaves, but
omitted `tasks-time-task`, the shared leaf for My week and Team.

## Fix

Include the time-view leaf in the existing route match, preserving the wait for
navigation settlement and the standalone content-ID match. An audit of task-ID
route parameters found no other leaves.

## How it was found

Review identified the missing route. A desktop dev walkthrough reproduced it
through row deletion after opening the task from My week, and through the direct
Team route. Team currently exposes totals rather than task-opening controls.

## Prevention

The deletion-history regression now includes deleted and surviving time-view
tasks. It fails without the added leaf because the deleted entry remains.

## Prior art

- [#14589](https://github.com/macro-inc/macro/pull/14589): matched the two other
  workspace task routes after navigation settled; this extends its coverage.
- [#14519](https://github.com/macro-inc/macro/pull/14519): matched email identity
  inside a workspace route rather than only its content ID.
- [#13759](https://github.com/macro-inc/macro/pull/13759): removed deleted project
  entries after leaving the project page.
