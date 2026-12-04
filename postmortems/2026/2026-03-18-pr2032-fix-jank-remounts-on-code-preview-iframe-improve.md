---
pr: 2032
title: "fix(code): fix jank remounts on code preview iframe, improve top bar styles"
date: 2026-03-18
area: "code"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/soup-view/soup-view-tabs.tsx"
  - "js/app/packages/block-code/component/Block.tsx"
  - "js/app/packages/block-code/component/HtmlPreview.tsx"
  - "js/app/packages/block-code/component/TopBar.tsx"
  - "js/app/packages/core/component/TopBar/ShareButton.tsx"
  - "js/app/packages/ui/components/TabbedControl.tsx"
  - "js/app/packages/ui/index.ts"
severity: user-facing
source: enriched
---

# fix(code): fix jank remounts on code preview iframe, improve top bar styles

[#2032](https://github.com/macro-inc/macro/pull/2032), merged 2026-03-18.

## Symptom

The code preview iframe visibly remounted.

## Root cause

_not recorded_

## Fix

Give `HtmlPreview` its own Suspense boundary in `Block.tsx` and memoize its document text. Replace the render-mode control with `TabbedControl` and update the share dialog buttons.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
