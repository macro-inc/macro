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
source: enriched
---

# fix(unified-list): add tag filtering to email and tasks views

[#7837](https://github.com/macro-inc/macro/pull/7837), merged 2026-10-09.

## Symptom

Filter by tag on an email or task row could open global search or do nothing.

## Root cause

The row tag action depended on a Soup view context instead of updating the active email or task view.

## Fix

The email and task contexts expose `filterByTag`. Their lists pass it to tag controls so the selected tag filters the current tab.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
