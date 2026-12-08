---
pr: 13943
title: "fix(pptx): draw the selection highlight around the text, not the line box"
date: 2026-12-04
area: "pptx"
crates:
  - "crates/pptx_engine"
  - "apps/web"
paths:
  - "crates/pptx_engine/src/render/text.rs"
  - "crates/pptx_engine/src/inspect/test.rs"
  - "apps/web/src/lib/core/pptx-engine/types.ts"
  - "apps/web/src/features/block-pptx/core/caret.ts"
  - "apps/web/src/features/block-pptx/core/caret.test.ts"
severity: user-facing
source: written
---

## Symptom

The text selection highlight in a slide text box sat slightly off
vertically: more room above capitals than below the baseline.

## Root cause

The caret and highlight spanned the engine's line box, which follows the
font-independent 1.2× line model with a full font size above the baseline,
so the space over the glyphs did not match the space under them.

## Fix

The engine reports each line's text extent (its fonts' ascent and descent
around the baseline) beside the line box, and the caret and highlight span
it. Neighbouring lines whose text overlaps split the overlap.

## How it was found

Seen while selecting a slide title; measured on crops at 2× device pixels.

## Prevention

`inspect::test::text_layout_reports_the_text_extent_apart_from_line_spacing`
and the caret unit tests pin the extent and the highlight geometry.

## Prior art

None found; #13918 fixed the click counting for the same selection, not its
geometry.
