---
pr: 13910
title: "fix(pptx): keep ribbon controls from overlapping at any width or zoom"
date: 2026-12-04
area: "pptx"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-pptx/browser-test/README.md"
  - "apps/web/src/features/block-pptx/browser-test/pptx-ribbon-layout.browser.e2e.ts"
  - "apps/web/src/features/block-pptx/components/chart-controls.tsx"
  - "apps/web/src/features/block-pptx/components/ribbon/animations-tab.tsx"
  - "apps/web/src/features/block-pptx/components/ribbon/controls.tsx"
  - "apps/web/src/features/block-pptx/components/ribbon/deck-setup-controls.tsx"
  - "apps/web/src/features/block-pptx/components/ribbon/equation-tab.tsx"
  - "apps/web/src/features/block-pptx/components/ribbon/home-tab.tsx"
  - "apps/web/src/features/block-pptx/components/ribbon/insert-tab.tsx"
  - "apps/web/src/features/block-pptx/components/ribbon/other-tabs.tsx"
  - "apps/web/src/features/block-pptx/components/ribbon/picture-format-tab.tsx"
  - "apps/web/src/features/block-pptx/components/ribbon/review-tab.tsx"
  - "apps/web/src/features/block-pptx/components/ribbon/ribbon.tsx"
  - "apps/web/src/features/block-pptx/components/ribbon/slide-master-tab.tsx"
  - "apps/web/src/features/block-pptx/components/smartart/smartart-tabs.tsx"
  - "postmortems/2026/2026-12-04-pr13910-keep-ribbon-controls-from-overlapping-at-any-width-or-zoom.md"
severity: user-facing
source: written
---

# fix(pptx): keep ribbon controls from overlapping at any width or zoom

[#13910](https://github.com/macro-inc/macro/pull/13910), merged 2026-12-04.

## Symptom

The presentation editor's ribbon drew its captioned controls over each other on every tab: Home's New slide, Layout and Section; all of Insert; Design's Background, Colors, Fonts and Slide Size. Design's row was also clipped at its left edge. Browser zoom made it worse. The icons in captioned buttons were also invisible.

## Root cause

#8859 migrated `RibbonTextButton`, `RibbonPopover` and the Crop split button from `size="sm" square` to `size="icon-sm"`, which became a fixed `w-7 aspect-square` box. Captions (`whitespace-nowrap`) overflowed the 28px box in both directions because it centres its content, so the first control spilled left of the row. The same redesign stopped Button from sizing descendant SVGs, and the unsized icons in auto-width buttons laid out 0px wide.

## Fix

Captioned controls use the labelled `sm` size, and their glyphs are sized on the icon. Ribbon groups register with the ribbon, which drops captions to icons rightmost group first through the shared `createLabelCollapse` until the tab fits, then scrolls. Captions no longer repeat themselves in tooltips; a collapsed caption or a disabled control keeps its tooltip.

## How it was found

Reported from dev with a real deck at 140% browser zoom. Reproduced in the block-pptx browser fixture with the Dickinson College sample deck at 100/140/200%.

## Prevention

`pptx-ribbon-layout.browser.e2e.ts` opens every ribbon tab, including contextual ones, at four widths. It fails on spilled captions, 0px icons, overlapping controls, or a control before the row's start. The block-pptx browser suites are not in PR CI, so run them when changing the ribbon.

## Prior art

- [#9087](https://github.com/macro-inc/macro/pull/9087): another fallout of #8859. Its call sites relied on Button's old defaults (variant, glyph size). Re-check every call site after a shared primitive's defaults change.
- [#3327](https://github.com/macro-inc/macro/pull/3327): `icon-sm` is meant for icon-only controls. Use `sm` for captioned ones.
- [#6966](https://github.com/macro-inc/macro/pull/6966) and [#12008](https://github.com/macro-inc/macro/pull/12008): collapse labels to icons at narrow widths with `createLabelCollapse`, which the ribbon now reuses.
