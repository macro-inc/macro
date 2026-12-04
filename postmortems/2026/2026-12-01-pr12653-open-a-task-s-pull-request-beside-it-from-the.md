---
pr: 12653
title: "fix(tasks): open a task's pull request beside it from the side panel"
date: 2026-12-01
area: "tasks"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-md/component/sidepanel/GithubSidePanelSection.test.tsx"
  - "apps/web/src/features/block-md/component/sidepanel/GithubSidePanelSection.tsx"
  - "apps/web/src/features/block-md/component/sidepanel/MarkdownSidePanelSections.tsx"
severity: user-facing
source: backfilled
---

# fix(tasks): open a task's pull request beside it from the side panel

[#12653](https://github.com/macro-inc/macro/pull/12653), merged 2026-12-01.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

The pull request title in a task's side panel opened the PR view in the task's own pane, so a click or a shift-click replaced the task. It now opens the way the header PR pill does, with the same options and mousedown handling: beside the task on desktop, reusing a split that already shows the PR, and in place on touch. The GitHub section moves to its own file so the behavior has a test, and its PR list now goes through `queryReadyGate`, so cached PRs stay on screen after a failed refetch and a paused query no longer suspends the panel.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/block-md/component/sidepanel/GithubSidePanelSection.test.tsx`

## Prior art

_not recorded_
