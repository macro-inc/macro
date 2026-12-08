---
pr: 14300
title: "fix(pptx): fold a ribbon group only while the row has no room for it"
date: 2026-12-06
area: "pptx"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-pptx/browser-test/pptx-ribbon-layout.browser.e2e.ts"
  - "apps/web/src/features/block-pptx/components/ribbon/ribbon.tsx"
  - "apps/web/src/lib/core/signal/create-label-collapse.test.ts"
  - "apps/web/src/lib/core/signal/create-label-collapse.ts"
  - "postmortems/2026/2026-12-06-pr14300-fold-a-ribbon-group-only-while-the-row-has-no-room.md"
severity: user-facing
source: written
---

# fix(pptx): fold a ribbon group only while the row has no room for it

[#14300](https://github.com/macro-inc/macro/pull/14300).

## Symptom

On the presentation ribbon's Home tab at 1100 px, Paragraph, Drawing and Editing were each folded into a single button while about 170 px of the row stayed empty.

## Root cause

The ribbon's fit (#14029) applied steps strictly in order, rightmost group first through small, icons and folded, and kept the shortest prefix that fits. A wide group's fold frees much more than the last bit needed, but the earlier steps taken for the groups to its right were never revisited.

## Fix

`createLabelCollapse` gained an opt-in `restore`: after a fit is found, collapsed steps are brought back, latest first, whenever the row still fits. The ribbon opts in. Other callers keep the prefix behaviour.

## How it was found

A visual sweep of the ribbon at 1100 px.

## Prevention

The layout test checks how many groups fold at 1100 px; `restoreWhileFits` has unit tests.

## Prior art

[#13910](https://github.com/macro-inc/macro/pull/13910) kept ribbon controls from overlapping at any width; its layout test is where this check lives.
