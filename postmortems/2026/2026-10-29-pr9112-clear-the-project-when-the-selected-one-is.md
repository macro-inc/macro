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
source: enriched
---

# fix(tasks): clear the project when the selected one is clicked again

[#9112](https://github.com/macro-inc/macro/pull/9112), merged 2026-10-29.

## Symptom

Clicking the selected Project option on a task did not clear the project.

## Root cause

`PropertyEntitySelector` cleared its single-select set and immediately re-added the clicked entity, so the editor saw no change to save.

## Fix

`PropertyEntitySelector.tsx` re-adds the ID only if it was not selected. Clicking the active project leaves an empty selection that the editor can save.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/property/editors/popover/EntityEditor.test.tsx` covers clearing the selected project.

## Prior art

- [#7384](https://github.com/macro-inc/macro/pull/7384): Updated assignment from shared task and project views.
