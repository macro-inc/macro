---
pr: 13258
title: "fix(lists): let Enter on a control beside a list do what a click does"
date: 2026-12-03
area: "lists"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/components/list/README.md"
  - "apps/web/src/components/list/browser-test/list-enter.browser.e2e.ts"
  - "apps/web/src/components/list/browser-test/list-enter.html"
  - "apps/web/src/components/list/browser-test/list-enter.tsx"
  - "apps/web/src/components/list/browser-test/playwright.config.ts"
  - "apps/web/src/components/list/browser-test/vite.config.ts"
  - "apps/web/src/components/list/use-list-interactions.ts"
  - "apps/web/src/features/channels-view/components/rail/ChannelsRail.tsx"
  - "apps/web/src/features/drive-view/browser-test/list-enter.tsx"
  - "apps/web/src/features/drive-view/drive-list-activation.ts"
  - "apps/web/src/features/drive-view/views/drive-list.tsx"
  - "apps/web/src/features/home/components/HomeList.tsx"
  - "apps/web/src/features/reviews-view/components/ReviewsList.tsx"
  - "apps/web/src/features/tasks-view/components/task-list/TaskList.tsx"
  - "apps/web/src/features/tasks-view/components/task-list/TaskListContinuationRow.tsx"
  - "apps/web/src/features/video-tutorials/components/TutorialEntries.test.tsx"
  - "docs/agent-guide/channels.md"
  - "docs/agent-guide/files.md"
  - "docs/agent-guide/home.md"
  - "docs/agent-guide/tasks.md"
severity: user-facing
source: enriched
---

# fix(lists): let Enter on a control beside a list do what a click does

[#13258](https://github.com/macro-inc/macro/pull/13258), merged 2026-12-03.

## Symptom

Pressing Enter on a tutorial or another control beside Tasks, Home, Reviews, or Chat could open a highlighted row or collapse a channel group.

## Root cause

The shared list handler captured Enter based on selection even when the focused button or link was outside its rows.

## Fix

Add a list `element` boundary to `useListInteractions`. Leave Enter and Shift+Enter on controls outside item rows to the control, and retain row shortcuts inside the list.

## How it was found

_not recorded_

## Prevention

`apps/web/src/components/list/browser-test/list-enter.browser.e2e.ts` covers list and adjacent control behavior.

## Prior art

- [#13252](https://github.com/macro-inc/macro/pull/13252): It applied the same keyboard rule in Drive.
