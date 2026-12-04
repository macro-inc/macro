---
pr: 10422
title: "fix(markdown): keep the reading position when neighbouring splits close"
date: 2026-11-12
area: "markdown"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/components/app/split-layout/README.md"
  - "apps/web/src/components/app/split-layout/browser-test/fixture.tsx"
  - "apps/web/src/components/app/split-layout/browser-test/tiled-splits.browser.e2e.ts"
  - "apps/web/src/features/block-md/component/Notebook.tsx"
  - "apps/web/src/lib/core/util/scrollAnchor.test.ts"
  - "apps/web/src/lib/core/util/scrollAnchor.ts"
severity: user-facing
source: backfilled
---

# fix(markdown): keep the reading position when neighbouring splits close

[#10422](https://github.com/macro-inc/macro/pull/10422), merged 2026-11-12.

## Symptom

_not recorded_

## Root cause

With several splits open, closing the splits beside a markdown document widens it, its text rewraps under an unchanged scrollTop, and the reader lands somewhere else in the document. Chromium and Firefox correct this with CSS scroll anchoring; WebKit (Safari and the iOS app) has none.

MACRO-01a1cb96-2e95-7550-bf30-a6c002227880

Before/after recordings: https://claude.ai/artifact/9NRpPDGn65DQLxZRSnYAtN

## Fix

- `keepScrollAnchorOnResize` (`@core/util/scrollAnchor`) takes a scroll anchor as the reader scrolls, and again when the content changes height at the same width, and holds it while the layout settles after the scroll container's width changes. It leaves a hold that is already running alone, so opening a split from a click still keeps the clicked element in view.
- Scroll anchors are measured from the scroll container's top edge rather than the viewport's, so a container that moves (a split above it closing) is not taken for a reflow.
- Capturing an anchor finds the first visible block by binary search instead of measuring every block above the viewport.
- The markdown `Notebook` uses it on its scroll container.
- The split-layout browser suite places a document between three splits with browser scroll anchoring off and closes the splits on both sides; the text at the top stays on the top line (498px off without the fix).

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/components/app/split-layout/browser-test/fixture.tsx`
- `apps/web/src/components/app/split-layout/browser-test/tiled-splits.browser.e2e.ts`
- `apps/web/src/lib/core/util/scrollAnchor.test.ts`

## Prior art

_not recorded_
