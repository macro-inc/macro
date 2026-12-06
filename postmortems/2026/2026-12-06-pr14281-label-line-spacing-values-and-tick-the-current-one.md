---
pr: 14281
title: "fix(pptx): label Line spacing's values as PowerPoint does and tick the current one"
date: 2026-12-06
area: "pptx"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-pptx/browser-test/pptx-ribbon-menus.browser.e2e.ts"
  - "apps/web/src/features/block-pptx/components/ribbon/home-tab.tsx"
  - "postmortems/2026/2026-12-06-pr14281-label-line-spacing-values-and-tick-the-current-one.md"
severity: user-facing
source: written
---

# fix(pptx): label Line spacing's values as PowerPoint does and tick the current one

[#14281](https://github.com/macro-inc/macro/pull/14281).

## Symptom

Home ▸ Line spacing listed 1.50 and 2.50 and showed no current value, while Character spacing beside it ticks its own.

## Root cause

The labels used `toFixed(2)` for every fractional value, so 1.5 read 1.50. The rows were plain items: nothing read the paragraphs' spacing, which lives on the shape outline's paragraph format, not the text layout the other paragraph controls use.

## Fix

Fractional values print as they are (1.15, 1.5) and whole ones with one decimal. The menu ticks the spacing shared by the edited paragraphs, or by every paragraph of the selected shapes, as the Format pane's line spacing field reads it.

## How it was found

A visual sweep of main against PowerPoint.

## Prevention

`pptx-ribbon-menus.browser.e2e.ts` checks the labels and that the picked value is ticked.

## Prior art

None found; the Format pane's `paragraph()` accessor is the same read.
