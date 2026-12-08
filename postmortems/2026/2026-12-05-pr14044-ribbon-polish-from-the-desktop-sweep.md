---
pr: 14044
title: "fix(pptx): ribbon polish from the desktop sweep (MACRO-8074)"
date: 2026-12-05
area: "pptx"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-pptx/browser-test/pptx-ribbon-layout.browser.e2e.ts"
  - "apps/web/src/features/block-pptx/components/chart-controls.tsx"
  - "apps/web/src/features/block-pptx/components/ribbon/animations-tab.tsx"
  - "apps/web/src/features/block-pptx/components/ribbon/controls.tsx"
  - "apps/web/src/features/block-pptx/components/ribbon/equation-tab.tsx"
  - "apps/web/src/features/block-pptx/components/ribbon/home-tab.tsx"
  - "apps/web/src/features/block-pptx/components/ribbon/insert-tab.tsx"
  - "apps/web/src/features/block-pptx/components/ribbon/other-tabs.tsx"
  - "apps/web/src/features/block-pptx/components/ribbon/ribbon.tsx"
  - "apps/web/src/features/block-pptx/views/pptx-editor.tsx"
  - "postmortems/2026/2026-12-05-pr14044-ribbon-polish-from-the-desktop-sweep.md"
severity: user-facing
source: written
---

# fix(pptx): ribbon polish from the desktop sweep (MACRO-8074)

[#14044](https://github.com/macro-inc/macro/pull/14044).

## Symptom

In the presentation editor's ribbon:

- View ▸ Zoom showed an empty box at Fit, and zooming in or out from Fit jumped as if from 100%.
- Slide Master's captions were cut off.
- Equation's Display showed as a dark chip floating beside Linear.
- The Insert ▸ Table size grid's empty cells were almost invisible in dark mode.
- Toggles that were off, such as Animation Pane, Notes and Ruler, were drawn as white, pressed-looking buttons.

## Root cause

- **Zoom:** the ribbon read only the explicit zoom setting, which is empty at Fit. It never read the scale the editor actually draws at.
- **Captions:** large menu buttons kept their captions on one line inside a capped width, so the captions were cut.
- **Equation Display:** Display was a labelled toggle that used the primary variant while it was on.
- **Table grid:** the empty cells used a border and fill that were too faint against the dark menu surface.
- **Toggles:** many ribbon toggles swapped `variant` between `primary` and `ghost` instead of marking `aria-pressed`. The swap also sent any caller that omitted `variant` to Button's primary default.

## Fix

- `RibbonEnv.zoomLevel` exposes the drawn scale. The Zoom box and the zoom steps use it, and Fit is a plain command.
- Large captions wrap to two lines, with the ▾ held to the last word.
- Linear and Display are a small stacked pair.
- The table grid's empty cells get a visible border and fill.
- Toggles stay `ghost` with `aria-pressed`. `RibbonButton` and `SheetTile` set `ghost` explicitly.

## How it was found

The desktop polish sweep of the presentation editor (MACRO-8074), checked against PowerPoint screenshots.

## Prevention

- `pptx-ribbon-layout.browser.e2e.ts` adds a test for the Zoom box at Fit and for stepping from it. Its existing tests catch spilled captions on every tab.
- The pressed look now comes from the shared Button's `aria-pressed` state, which is the convention in the design-system rule. Swapping variants bypassed it.

## Prior art

- [#13910](https://github.com/macro-inc/macro/pull/13910): captioned ribbon controls overflowed a fixed `icon-sm` box. Use the labelled `sm` size and let captions fit. This PR extends that to large menu captions, which now wrap.
- [#7191](https://github.com/macro-inc/macro/pull/7191): a selected state drawn with hand-picked colors ignored the theme. Set `aria-pressed` and let Button draw the semantic pressed fill. This PR applies that rule to the ribbon's toggles.
