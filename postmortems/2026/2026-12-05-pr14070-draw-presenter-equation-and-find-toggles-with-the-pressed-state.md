---
pr: 14070
title: "fix(pptx): draw presenter, equation and find toggles with the pressed state (MACRO-8074)"
date: 2026-12-05
area: "pptx"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-pptx/components/equation-editor.tsx"
  - "apps/web/src/features/block-pptx/components/find-replace.tsx"
  - "apps/web/src/features/block-pptx/components/presenter-view.tsx"
  - "postmortems/2026/2026-12-05-pr14070-draw-presenter-equation-and-find-toggles-with-the-pressed-state.md"
severity: user-facing
source: written
---

# fix(pptx): draw presenter, equation and find toggles with the pressed state (MACRO-8074)

[#14070](https://github.com/macro-inc/macro/pull/14070).

## Symptom

- In Presenter View, All slides and Black screen turned into white primary chips while on.
- In the equation editor, Display was drawn in an accent tint that no other control in the app uses, and in Find so were Match case and Whole words.

## Root cause

These controls predate the shared toggle convention. They chose their look by state: a variant swap in Presenter View, and hand-styled `<button>`s with an accent tint in the other two. The ribbon's toggles were moved to `aria-pressed` in #14044, and these were left behind.

## Fix

They are ghost Buttons marked with `aria-pressed`, so the shared Button draws the pressed fill. Find's Replace… is a ghost Button as well.

## How it was found

Review of #14044 found them while checking the ribbon's toggles.

## Prevention

`rg "? 'primary'" src/features/block-pptx` now finds no state-swapped variant. The remaining `bg-accent-bg` uses in block-pptx mark selected rows in lists and tabs, not toggles.

## Prior art

- [#7191](https://github.com/macro-inc/macro/pull/7191): a selected state drawn with hand-picked colors. Set `aria-pressed` and let Button draw the semantic pressed fill.
- [#14044](https://github.com/macro-inc/macro/pull/14044): the same fix for the ribbon's toggles.
