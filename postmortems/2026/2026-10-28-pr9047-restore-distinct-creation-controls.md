---
pr: 9047
title: "fix(saved-views): restore distinct creation controls"
date: 2026-10-28
area: "saved-views"
crates:
  - "web"
paths:
  - "apps/web/src/features/saved-views/AGENTS.md"
  - "apps/web/src/features/saved-views/components/saved-view-list.tsx"
  - "apps/web/src/features/tasks-view/AGENTS.md"
  - "apps/web/src/features/tasks-view/views/task-saved-views.tsx"
  - "docs/agent-guide/images/saved-view-create-controls.png"
  - "docs/agent-guide/tasks.md"
  - "docs/design/saved-views.md"
severity: user-facing
source: backfilled
---

# fix(saved-views): restore distinct creation controls

[#9047](https://github.com/macro-inc/macro/pull/9047), merged 2026-10-28.

## Symptom

_not recorded_

## Root cause

The saved-view section should retain its compact creation shortcut when empty without replacing the empty-state action's visible label.

## Fix

- Keep the section-header **+** available in every state.
- Restore the labeled **Create view** button in the desktop and mobile empty state.
- Isolate the header button's keyboard scope so Enter creates a draft instead of opening a task.
- Update the saved-view guides and preserve the existing draft lifecycle.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
