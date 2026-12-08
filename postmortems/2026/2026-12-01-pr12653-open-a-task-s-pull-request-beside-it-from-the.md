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
source: enriched
---

# fix(tasks): open a task's pull request beside it from the side panel

[#12653](https://github.com/macro-inc/macro/pull/12653), merged 2026-12-01.

## Symptom

Clicking a pull request in a task's GitHub side panel could replace the task, even with Shift held.

## Root cause

The side-panel action did not share the task header PR pill's split navigation and mouse-down handling.

## Fix

`GithubSidePanelSection.tsx` uses the header pill's navigation options, opening beside the task on desktop or reusing a split already showing the PR. Its `queryReadyGate` also keeps cached PRs available on a failed refetch.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/block-md/component/sidepanel/GithubSidePanelSection.test.tsx` covers the PR section behavior.

## Prior art

None found.
