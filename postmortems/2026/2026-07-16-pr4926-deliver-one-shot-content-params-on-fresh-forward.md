---
pr: 4926
title: "fix(splits): deliver one-shot content params on fresh forward navigation"
date: 2026-07-16
area: "splits"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/PreviewPanel.tsx"
  - "apps/web/src/components/app/split-layout/layoutManager.ts"
  - "apps/web/src/components/app/split-layout/tests/layoutManager.test.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/core/BlockLink.tsx"
severity: user-facing
source: enriched
---

# fix(splits): deliver one-shot content params on fresh forward navigation

[#4926](https://github.com/macro-inc/macro/pull/4926), merged 2026-07-16.

## Symptom

Opening a target in a channel through same-split navigation or preview could flash the latest messages before jumping to the target.

## Root cause

`reattach()` stripped one-shot content parameters before every mount, and the preview's separate mount also omitted target parameters.

## Fix

`layoutManager.ts` delivers parameters on fresh forward navigation while preserving the history rules. `PreviewPanel.tsx` and `BlockLink.tsx` pass target data to the initial mount.

## How it was found

_not recorded_

## Prevention

`apps/web/src/components/app/split-layout/tests/layoutManager.test.ts` adds coverage for forward, merge-history, back/forward, history removal, and explicit parameter preservation.

## Prior art

None found.
