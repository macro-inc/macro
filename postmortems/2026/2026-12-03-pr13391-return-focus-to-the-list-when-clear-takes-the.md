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
source: backfilled
---

# fix(lists): return focus to the list when Clear takes the toolbar away

[#13391](https://github.com/macro-inc/macro/pull/13391), merged 2026-12-03.

## Symptom

_not recorded_

## Root cause

Clearing a list's selection removes its selection toolbar. When one of the toolbar's own buttons had focus, focus fell to the page body. That happens after a click on Clear or its close button (Chromium focuses a clicked button), or Enter or Escape pressed on Clear. The list's keys kept working, because the hotkey engine keeps the split's scope until the next focus event. Tab did not: it started over from the top of the page and could land outside the app, for instance on a notification prompt, and only then did the list's keys stop.

## Fix

The fix lives in the shared toolbar (`EntitySelectionToolbarModal`), the one place every list's Clear goes through:

- The toolbar tracks whether the person is using it. A press on it, or focus moving into it, sets the flag; focus moving to an element outside it clears the flag. The press matters because Safari and Firefox on macOS don't focus a clicked button: focus moves to the nearest focusable ancestor, the split's own element.
- When it unmounts while in use, it checks focus on the next microtask. If focus fell to the page or to an element around the list, it focuses the list. The microtask keeps the cleanup itself free of reads.
- Each list passes the element that holds its keyboard focus as a new required `list` prop. The type checker makes sure no list is left out:
  - the Soup view root, for Calls, Customers and the other Soup lists;
  - the Mail, Tasks, Home, Drive, Reviews and Projects grids.
- Focus that had already moved elsewhere stays where it is. That covers the Actions command menu, the CRM Merge dialog, and a button beside the list that Escape was pressed on.

The hotkey engine is unchanged. Focus on the list element is focus at its highlighted row: Soup keeps the highlight in its own state, and the list controller's grids point at it with `aria-activedescendant`.

The list browser fixture now mounts the real toolbar over its Tasks pane and its Soup pane, inside a split panel as the app does. Its new cases fail without the fix: a click on Clear or the close button, a click that leaves Clear unfocused as Safari's does, and Enter or Escape on Clear.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/components/list/browser-test/list-enter.browser.e2e.ts`
- `apps/web/src/components/list/browser-test/list-enter.tsx`

## Prior art

_not recorded_
