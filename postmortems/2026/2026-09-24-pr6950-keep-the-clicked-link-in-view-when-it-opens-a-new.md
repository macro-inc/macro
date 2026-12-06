---
pr: 6950
title: "fix(splits): keep the clicked link in view when it opens a new split"
date: 2026-09-24
area: "splits"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/split-layout/components/SplitPanel.tsx"
  - "apps/web/src/components/app/split-layout/context.ts"
  - "apps/web/src/components/app/split-layout/layout.ts"
  - "apps/web/src/features/block-md/component/Notebook.tsx"
  - "apps/web/src/features/block-md/component/scrollAnchor.test.ts"
  - "apps/web/src/features/block-md/component/scrollAnchor.ts"
  - "apps/web/src/lib/core/util/scrollAnchor.test.ts"
  - "apps/web/src/lib/core/util/scrollAnchor.ts"
severity: user-facing
source: enriched
---

# fix(splits): keep the clicked link in view when it opens a new split

[#6950](https://github.com/macro-inc/macro/pull/6950), merged 2026-09-24.

## Symptom

Clicking a link that opened another split could scroll the clicked link out of view in the original split.

## Root cause

The new split narrowed the source panel, and text reflow preserved the old scroll position or anchored other content.

## Fix

Record the last pointer target in `SplitPanel.tsx` and capture its position before opening a new split. Hold that position across layout resizes until the hold expires or the user interacts with the scroller.

## How it was found

Measurements showed the clicked link moving below the viewport in both a document and a channel.

## Prevention

No new regression test added.

## Prior art

- [#6867](https://github.com/macro-inc/macro/pull/6867): Preserved the reading position during another layout resize.
