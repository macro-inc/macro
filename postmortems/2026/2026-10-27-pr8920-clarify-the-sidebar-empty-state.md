---
pr: 8920
title: "fix(saved-views): clarify the sidebar empty state"
date: 2026-10-27
area: "saved-views"
crates:
  - "web"
paths:
  - "apps/web/src/features/saved-views/AGENTS.md"
  - "apps/web/src/features/saved-views/components/saved-view-list.tsx"
  - "apps/web/src/features/saved-views/components/saved-view-picker.tsx"
  - "apps/web/src/features/tasks-view/AGENTS.md"
  - "apps/web/src/features/tasks-view/views/task-saved-views.tsx"
  - "apps/web/src/lib/i18n/locales/en/view-menus.ts"
  - "docs/agent-guide/tasks.md"
  - "docs/design/saved-views.md"
severity: user-facing
source: enriched
---

# fix(saved-views): clarify the sidebar empty state

[#8920](https://github.com/macro-inc/macro/pull/8920), merged 2026-10-27.

## Symptom

An empty saved-view list had verbose copy and could show two create controls.

## Root cause

The header always rendered its create action even when the empty state offered one.

## Fix

Make the header action optional in `saved-view-list.tsx` and put a single Create view action in the expanded empty state. Reuse the unsaved draft flow and close the mobile picker before opening it.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
