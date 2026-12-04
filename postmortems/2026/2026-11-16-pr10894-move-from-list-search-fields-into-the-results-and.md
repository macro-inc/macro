---
pr: 10894
title: "fix(search): move from list search fields into the results and keep the search on Escape"
date: 2026-11-16
area: "search"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/components/list/use-list-interactions.ts"
  - "apps/web/src/components/view-shell/ListHeader.test.tsx"
  - "apps/web/src/components/view-shell/ListHeader.tsx"
  - "apps/web/src/components/view-shell/SearchBar.tsx"
  - "apps/web/src/components/view-shell/browser-test/list-search.browser.e2e.ts"
  - "apps/web/src/components/view-shell/browser-test/list-search.html"
  - "apps/web/src/components/view-shell/browser-test/list-search.tsx"
  - "apps/web/src/components/view-shell/list-search-escape.ts"
  - "apps/web/src/features/calls-view/components/calls-header.tsx"
  - "apps/web/src/features/crm/activity-tasks-adapter.tsx"
  - "apps/web/src/features/crm/views/activity-section.tsx"
  - "apps/web/src/features/crm/views/crm-workspace.tsx"
  - "apps/web/src/features/drive-view/views/drive-header.tsx"
  - "apps/web/src/features/email-view/components/EmailHeader.tsx"
  - "apps/web/src/features/email-view/email-view.tsx"
  - "apps/web/src/features/email-view/use-email-list-hotkeys.ts"
  - "apps/web/src/features/email-view/use-email-view-hotkeys.test.tsx"
  - "apps/web/src/features/email-view/use-email-view-hotkeys.ts"
  - "apps/web/src/features/next-soup/soup-view/soup-view.tsx"
  - "apps/web/src/features/next-soup/soup-view/use-soup-view-hotkeys.ts"
  - "apps/web/src/features/projects/views/projects-collection.tsx"
  - "apps/web/src/features/reviews-view/reviews-view.tsx"
  - "apps/web/src/features/routines/components/routines-list.tsx"
  - "apps/web/src/features/tasks-view/components/TasksHeader.tsx"
  - "apps/web/src/features/tasks-view/tasks-view.tsx"
  - "docs/agent-guide/email.md"
  - "docs/agent-guide/navigation.md"
severity: user-facing
source: backfilled
---

# fix(search): move from list search fields into the results and keep the search on Escape

[#10894](https://github.com/macro-inc/macro/pull/10894), merged 2026-11-16.

## Symptom

_not recorded_

## Root cause

The search field in the list views' header trapped the keyboard: after typing a query there was no way to reach the results without the mouse, and Escape threw the query and its results away. The dedicated Search view already hands off to its list on Enter and ArrowDown; the list views did not.

## Fix

The field owns the keys instead of each view. Its `onEscape` callback becomes `focusResults()`, which only asks the view to focus its list. For ArrowDown and Enter the field then runs the list's own "go to first item" command, so any list on the shared list interactions lands on its first row, scrolled into view, with no code in the view. When the view focuses nothing (a tab with no list on screen), the keys stay in the field. The field also registers the split's Escape that clears a search, so no view had to add one. It is unmounted whenever a thread or other detail replaces the list header, so that view's Escape still runs first; the reading pane has its own hotkey scope and keeps handing the keyboard back to the list before anything is cleared.

Escape in a list now steps back in a fixed order:

```
selection  ->  search  ->  the view's own step (Email: back to its default tab)
```

Two changes make that order deterministic rather than dependent on registration order: "Clear selection" in the shared list interactions and in Email's list runs at high priority, and Email's return to its default tab is conditional on no search.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/components/view-shell/ListHeader.test.tsx`
- `apps/web/src/components/view-shell/browser-test/list-search.browser.e2e.ts`
- `apps/web/src/components/view-shell/browser-test/list-search.html`
- `apps/web/src/components/view-shell/browser-test/list-search.tsx`
- `apps/web/src/features/email-view/use-email-view-hotkeys.test.tsx`

## Prior art

_not recorded_
