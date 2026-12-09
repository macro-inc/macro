---
pr: 13391
title: "fix(lists): return focus to the list when Clear takes the toolbar away"
date: 2026-12-03
area: "lists"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/components/list/browser-test/list-enter.browser.e2e.ts"
  - "apps/web/src/components/list/browser-test/list-enter.tsx"
  - "apps/web/src/features/drive-view/views/drive-list.tsx"
  - "apps/web/src/features/email-view/components/EmailList.tsx"
  - "apps/web/src/features/entity/EntitySelectionToolbar.tsx"
  - "apps/web/src/features/entity/EntitySelectionToolbarModal.tsx"
  - "apps/web/src/features/home/components/HomeList.tsx"
  - "apps/web/src/features/next-soup/soup-view/soup-entity-selection-toolbar.tsx"
  - "apps/web/src/features/next-soup/soup-view/soup-view.tsx"
  - "apps/web/src/features/projects/views/projects-list.tsx"
  - "apps/web/src/features/reviews-view/components/ReviewsList.tsx"
  - "apps/web/src/features/tasks-view/components/task-list/TaskList.tsx"
  - "docs/agent-guide/ui-conventions.md"
severity: user-facing
source: enriched
---

# fix(lists): return focus to the list when Clear takes the toolbar away

[#13391](https://github.com/macro-inc/macro/pull/13391), merged 2026-12-03.

## Symptom

Clearing a selection from its toolbar could move focus to the page body, so the next Tab left the list's context.

## Root cause

Unmounting `EntitySelectionToolbarModal` removed the focused button and did not return focus to the originating list.

## Fix

The shared selection toolbar receives a list accessor and tracks whether a press or focus came from the toolbar. When clearing removes a toolbar in use, focus returns to the list.

## How it was found

_not recorded_

## Prevention

`components/list/browser-test/list-enter.browser.e2e.ts` covers Clear, close, keyboard dismissal, and clearing from an outside control.

## Prior art

None found.
