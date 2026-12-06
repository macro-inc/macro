---
pr: 14103
title: "fix(pptx): ribbon visual pass in light and dark"
date: 2026-12-05
area: "pptx"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-pptx/browser-test/README.md"
  - "apps/web/src/features/block-pptx/browser-test/fixture.tsx"
  - "apps/web/src/features/block-pptx/components/ribbon/controls.tsx"
  - "apps/web/src/features/block-pptx/components/ribbon/review-tab.tsx"
  - "postmortems/2026/2026-12-05-pr14103-ribbon-visual-pass-in-light-and-dark.md"
severity: user-facing
source: written
---

# fix(pptx): ribbon visual pass in light and dark

[#14103](https://github.com/macro-inc/macro/pull/14103).

## Symptom

- On the Review tab, a ▾ stood alone to the right of Show Comments.
- In narrow groups, the group's name ran into its launcher button (e.g. "WordArt Styles↘").

## Root cause

- Show Comments was a large button followed by a separate menu trigger with a hidden label. The classic ribbon from #14029 lays a split command out as one control; that trigger was left as a free-standing ▾.
- The label row centred the name with fixed padding narrower than the absolutely placed launcher.

## Fix

- Show Comments is a `RibbonSplitButton`, which gained an optional `pressed` state.
- The label row pads both sides when there is a launcher.

## How it was found

A visual pass over every tab in light and dark at 100/140/200% zoom and narrow widths, before the stack merges.

## Prevention

The fixture's `?theme=Macro Light` or `?theme=Macro Dark` repeats the pass in either theme. `pptx-ribbon-layout.browser.e2e.ts` keeps checking spills and overlaps between controls.

## Prior art

- [#14029](https://github.com/macro-inc/macro/pull/14029): the classic ribbon and its split buttons; Show Comments now uses one.
- [#13910](https://github.com/macro-inc/macro/pull/13910): captions spilling out of their controls; this is the same kind of fit problem, in the group label row.
