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
source: backfilled
---

# fix(lists): let Enter on a control beside a list do what a click does

[#13258](https://github.com/macro-inc/macro/pull/13258), merged 2026-12-03.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

The list controller (`useListInteractions`) takes a new `element` option: the list's own grid, tree or group. With it, the controller applies the rule Drive adopted in #13252:

- Enter and Shift+Enter on a focused button or link do what a click does, unless the control sits in one of the list's item rows (`role` row, treeitem or option, or an `li`).
- A button inside a row that a click left focused, such as the row's checkbox, still leaves Enter to the list, so it opens the item as before. The same holds for Chat's rows, which are buttons themselves.
- Column headers count as controls even though their header row has `role="row"`, and so does a button marked `data-owns-enter` inside a row. Tasks' **Retry**, on a group's row that failed to load more, carries that mark.
- Moving the highlight with the arrows, j/k, Home or End, or extending the selection with Shift+Arrow, brings the keyboard back into `element`. Without this, clicking a sidebar view and pressing Down then Enter would press the view again instead of opening the item it landed on.
- A key that moves nothing (at either end of the list, or while Tasks holds an arrow as a group's next page loads) brings the keyboard in only from a button or link beside the list: one the Enter rule covers whose closest hotkey scope also holds the list. In the app, a pane's header controls, sidebar views and tutorials share the split's scope with its list, while an open preview has a nested scope of its own. So clicking a sidebar view, pressing Up at the top, then Enter still opens the item, while k or Home on Home's first row, pressed in an open preview (on its text or one of its buttons), leaves the keyboard there and the preview's own keys (a thread's n and p) keep working.

Home, Tasks, Reviews and Chat's sidebar pass their element. Drive's copy of the rule (`driveListKeyboard`) moves onto the option, so all five lists share one implementation.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/components/list/browser-test/list-enter.browser.e2e.ts`
- `apps/web/src/components/list/browser-test/list-enter.html`
- `apps/web/src/components/list/browser-test/list-enter.tsx`
- `apps/web/src/components/list/browser-test/playwright.config.ts`
- `apps/web/src/components/list/browser-test/vite.config.ts`
- `apps/web/src/features/drive-view/browser-test/list-enter.tsx`
- `apps/web/src/features/video-tutorials/components/TutorialEntries.test.tsx`

## Prior art

_not recorded_
