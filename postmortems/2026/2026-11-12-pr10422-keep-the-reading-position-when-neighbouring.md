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
source: enriched
---

# fix(markdown): keep the reading position when neighbouring splits close

[#10422](https://github.com/macro-inc/macro/pull/10422), merged 2026-11-12.

## Symptom

In WebKit, closing neighboring splits could move the reading position in a Markdown document.

## Root cause

The width change rewrapped text without scroll anchoring and left `scrollTop` at the old offset.

## Fix

Use `keepScrollAnchorOnResize` on the notebook scroller. Measure anchors relative to the scroll container, and hold the visible block while width reflow settles.

## How it was found

_not recorded_

## Prevention

Cover resize anchoring in `scrollAnchor.test.ts` and split closure in `tiled-splits.browser.e2e.ts`.

## Prior art

- [#6950](https://github.com/macro-inc/macro/pull/6950): previously anchored content during a split layout change.
