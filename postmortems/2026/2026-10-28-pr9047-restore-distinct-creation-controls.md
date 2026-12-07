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
source: enriched
---

# fix(saved-views): restore distinct creation controls

[#9047](https://github.com/macro-inc/macro/pull/9047), merged 2026-10-28.

## Symptom

The empty saved-view section lost its compact add shortcut or its labeled Create view action, and Enter on the header control could open a task.

## Root cause

The saved-view header and empty-state create actions were coupled, and the header control shared the task keyboard scope.

## Fix

Keep the header add button present and restore the labeled empty-state action. Forward the header control ref so the Tasks host can scope Enter to draft creation.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#8920](https://github.com/macro-inc/macro/pull/8920): changed the saved-view sidebar empty state.
