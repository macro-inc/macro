---
pr: 5171
title: "fix: keep soup preview open while a tab switch is still fetching"
date: 2026-07-24
area: "repo"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/split-layout/components/PopoverSplitRenderer.tsx"
  - "apps/web/src/components/app/split-layout/layoutManager.ts"
  - "apps/web/src/components/app/split-layout/tests/layoutManager.test.ts"
  - "apps/web/src/features/next-soup/soup-view/soup-view-tabs.tsx"
  - "apps/web/src/features/next-soup/soup-view/soup-view.tsx"
  - "apps/web/src/features/next-soup/soup-view/use-soup-preview-availability.test.ts"
  - "apps/web/src/features/next-soup/soup-view/use-soup-preview-availability.ts"
severity: user-facing
source: enriched
---

# fix: keep soup preview open while a tab switch is still fetching

[#5171](https://github.com/macro-inc/macro/pull/5171), merged 2026-07-24.

## Symptom

Selecting an uncached Noise tab could close the Inbox preview split. A tab switch could also leave content from the previous selection in the viewer.

## Root cause

The availability hook treated an empty result as settled once initial loading ended, even while placeholder rows were still being fetched and re-filtered for the new tab.

## Fix

The hook waits until loading, fetching, and placeholder data are all clear before closing the preview. A tab switch resets the viewer to its placeholder through the split handle.

## How it was found

_not recorded_

## Prevention

`use-soup-preview-availability.test.ts` covers preview availability during a transition, and `split-layout/tests/layoutManager.test.ts` checks a viewer reset without adding history.

## Prior art

- [#4838](https://github.com/macro-inc/macro/pull/4838): Addressed whether the Inbox preview engages when the view opens.
