---
pr: 14288
title: "fix(pptx): keep the shapes above an edited shape on top"
date: 2026-12-06
area: "pptx"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-pptx/browser-test/pptx-editor.browser.e2e.ts"
  - "apps/web/src/features/block-pptx/components/slide-stage.tsx"
  - "apps/web/src/features/block-pptx/primitives/create-slide-editor.ts"
  - "postmortems/2026/2026-12-06-pr14288-keep-the-shapes-above-an-edited-shape-on-top.md"
severity: user-facing
source: written
---

# fix(pptx): keep the shapes above an edited shape on top

[#14288](https://github.com/macro-inc/macro/pull/14288).

## Symptom

On a slide whose background is a full-slide box behind the logo and title, double-clicking the box to type in it blanked the slide: only the box showed until editing ended. Dragging such a shape did the same.

## Root cause

While a shape is dragged or edited, the stage draws layers instead of re-rendering the whole slide on each key: the engine's render of everything except the shape, then the shape alone on top. That stacking is right only for the topmost shape; a shape low in the stack was drawn over every shape above it.

## Fix

For a top-level shape the stage draws three layers: what is under it (the engine's z-order span from the back up to it, with the background), the shape, and the shapes above it (the span after it) as a new `front` layer. Shapes inside groups and views without span rendering keep the two-layer drawing.

## How it was found

A visual sweep of main with a real-world deck whose title slides sit on a full-slide box.

## Prevention

`pptx-editor.browser.e2e.ts` adds a full-slide box behind every shape, types into it, and checks the canvas pixel of the accent band above it.

## Prior art

[#14280](https://github.com/macro-inc/macro/pull/14280): a single-shape drag draws the shape on its own layer, so anything derived from the stored box must follow it. The front layer is not offset, so it needs no such handling.
