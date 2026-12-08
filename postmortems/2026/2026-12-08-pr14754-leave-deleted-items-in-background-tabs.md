---
pr: 14754
title: "fix(navigation): leave deleted items in background tabs"
date: 2026-12-08
area: "navigation"
crates:
  - "apps/web"
paths:
  - "apps/web/src/components/app/split-layout/leave-deleted-entry.ts"
  - "apps/web/src/components/app/split-layout/project-back-navigation.ts"
  - "apps/web/src/components/app/split-layout/tests/leave-deleted-entry.test.ts"
  - "apps/web/src/components/app/split-layout/tests/project-back-navigation.test.ts"
  - "apps/web/src/features/block-md/component/Block.tsx"
  - "apps/web/src/features/block-md/leave-deleted-markdown-block.ts"
  - "apps/web/src/features/drive-view/components/DriveDetailView.tsx"
  - "apps/web/src/features/tasks-view/leave-deleted-tasks.ts"
  - "apps/web/src/lib/split-router/router/pane-navigation.ts"
  - "docs/agent-guide/navigation.md"
  - "postmortems/2026/2026-12-08-pr14754-leave-deleted-items-in-background-tabs.md"
severity: user-facing
source: written
---

# fix(navigation): leave deleted items in background tabs

[#14754](https://github.com/macro-inc/macro/pull/14754).

## Symptom

Back in a background tab could reopen a deleted project. A tab left showing a deleted project, document, or task could return to an empty loading page.

## Root cause

Deletion cleanup walked only the open panes, excluding retained panes in parked tabs. Removing history alone also cannot remove a pane's sole entry: each matching current page must leave first. Parked Back and task-parent navigation additionally need to permit a destination already shown in another tab.

## Fix

Let the shared helper process all matching page departures before pruning every retained history. Project, document, and task callers provide their parked panes and existing list fallbacks; parked panes stay alive. Permit duplicate destinations only for parked navigation, and let newer navigation settle before each departure.

## How it was found

Reproduced with throwaway items in a local development build with the desktop tab gates forced. Deletion in a second tab left the first tab's history and currently displayed item stale.

## Prevention

Real-router tests cover parked project, document, and task history, current pages with and without prior entries, route aliases, cross-tab destination claims, browser history, and concurrent navigation. Fourteen regressions fail against the previous implementation; the affected router and helper suites pass.

## Prior art

- [#14567](https://github.com/macro-inc/macro/pull/14567): Established the shared deletion leave rule while history cleanup remained limited to open panes.
- [#14703](https://github.com/macro-inc/macro/pull/14703): Leave deleted current items before pruning their sole entries.
- [#11377](https://github.com/macro-inc/macro/pull/11377): Distinguished parked retained panes from open panes during tab cleanup.
- [#9441](https://github.com/macro-inc/macro/pull/9441): Tab switching parks and restores pane histories.
- [#13781](https://github.com/macro-inc/macro/pull/13781): Browser history keeps independent copies requiring deletion cleanup.
