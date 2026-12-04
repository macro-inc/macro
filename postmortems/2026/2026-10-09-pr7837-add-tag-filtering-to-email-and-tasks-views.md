---
pr: 7837
title: "fix(unified-list): add tag filtering to email and tasks views"
date: 2026-10-09
area: "unified-list"
crates:
  - "web"
paths:
  - "apps/web/src/features/email-view/components/EmailList.tsx"
  - "apps/web/src/features/email-view/email-view-context.tsx"
  - "apps/web/src/features/tasks-view/components/task-list/TaskGridLayout.tsx"
  - "apps/web/src/features/tasks-view/components/task-list/TaskList.tsx"
  - "apps/web/src/features/tasks-view/components/task-list/TaskListEntity.tsx"
  - "apps/web/src/features/tasks-view/tasks-view-context.tsx"
severity: user-facing
source: backfilled
---

# fix(unified-list): add tag filtering to email and tasks views

[#7837](https://github.com/macro-inc/macro/pull/7837), merged 2026-10-09.

## Symptom

When in the email view, clicking "Filter by tag" on a tag pill would:
- Navigate to the "all search" screen instead of staying in email
- Or do nothing at all because the email view didn't use `SoupViewContextProvider`

The expected behavior is that it should stay in the current view and filter by that tag.

## Root cause

_not recorded_

## Fix

This PR fixes the "filter by tag" functionality in the email and tasks views. Previously, clicking the "Filter by tag" button on an entity row tag in the email view would either navigate away to the search screen or do nothing (if no soup view context was available). The tasks view had a similar issue.

## How it was found

_not recorded_

## Prevention

- TypeScript and lint checks pass
- Code follows the same pattern used by the soup view context's `filterByTag` implementation
- Manual browser testing was blocked by backend connectivity issues in the cloud environment, but code analysis confirms the implementation is correct


<div><a href="https://cursor.com/agents/bc-5742a982-2df9-49d6-9c9f-a95748d671ba?cursor_ref=pr_footer&cursor_cta=open_in_web"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-web-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-web-light.png"></picture></a>&nbsp;<a href="https://cursor.com/background-agent?bcId=bc-5742a982-2df9-49d6-9c9f-a95748d671ba&cursor_ref=pr_footer&cursor_cta=open_in_cursor"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-cursor-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-cursor-light.png"></picture></a>&nbsp;</div>

## Prior art

_not recorded_
