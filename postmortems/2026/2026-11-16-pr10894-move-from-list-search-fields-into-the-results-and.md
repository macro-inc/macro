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
source: enriched
---

# fix(search): move from list search fields into the results and keep the search on Escape

[#10894](https://github.com/macro-inc/macro/pull/10894), merged 2026-11-16.

## Symptom

Typing in a list header search left keyboard focus in the field, and Escape cleared the query before the user could enter the results.

## Root cause

The hosted lists did not hand off search focus the way the dedicated Search view did. Search Escape behavior was owned separately by each view.

## Fix

Move the key handling into `ListHeaderSearch` and use `focusResults` to hand off to the list. Enter and ArrowDown select the first result, while the shared Escape handling preserves the query when moving out of the field.

## How it was found

_not recorded_

## Prevention

`list-search.browser.e2e.ts` covers first-result navigation and Escape with the real list hotkey integration.

## Prior art

None found.
