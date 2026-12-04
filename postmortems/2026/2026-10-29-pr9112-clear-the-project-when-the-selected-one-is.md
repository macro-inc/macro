---
pr: 9112
title: "fix(tasks): clear the project when the selected one is clicked again"
date: 2026-10-29
area: "tasks"
crates:
  - "web"
paths:
  - "apps/web/src/features/property/editors/popover/EntityEditor.test.tsx"
  - "apps/web/src/features/property/editors/selectors/PropertyEntitySelector.tsx"
severity: user-facing
source: backfilled
---

# fix(tasks): clear the project when the selected one is clicked again

[#9112](https://github.com/macro-inc/macro/pull/9112), merged 2026-10-29.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Clicking the selected project in a task's Project property did nothing: the single-select entity picker cleared and then re-added the clicked entity, so the selection never changed and the editor skipped the save. The picker now deselects the clicked entity when it is already selected, as its pinned options already did. The editor then saves an empty Project and the task drops out of the project. This fixes the task page, list, board and mobile pills, which all share the same popover editor.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/property/editors/popover/EntityEditor.test.tsx`

## Prior art

_not recorded_
