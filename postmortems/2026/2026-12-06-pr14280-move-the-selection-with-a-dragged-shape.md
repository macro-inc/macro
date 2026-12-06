---
pr: 14280
title: "fix(pptx): move the selection with a dragged shape"
date: 2026-12-06
area: "pptx"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-pptx/browser-test/pptx-editor.browser.e2e.ts"
  - "apps/web/src/features/block-pptx/views/pptx-editor.tsx"
  - "postmortems/2026/2026-12-06-pr14280-move-the-selection-with-a-dragged-shape.md"
severity: user-facing
source: written
---

# fix(pptx): move the selection with a dragged shape

[#14280](https://github.com/macro-inc/macro/pull/14280).

## Symptom

Dragging a picture (or any single shape) moved the picture with the pointer while its selection box and handles stayed where it started, until the drop. The picture looked torn away from its frame.

## Root cause

A single shape's move renders the shape on its own layer and offsets the layer with the pointer, and the dashed drag preview is hidden in that case because the layer already shows where the shape goes. The overlay's selection box still came from the shape's stored box, which only changes when the move is applied on release.

## Fix

While one shape moves with its layer, the selection box is drawn at the drag preview. The overlay computes its selection in a helper with early returns.

## How it was found

A visual sweep of main against PowerPoint and Google Slides, which move the frame with the object.

## Prevention

`pptx-editor.browser.e2e.ts` checks mid-drag that the selection moved with the pointer.

## Prior art

[#13944](https://github.com/macro-inc/macro/pull/13944): the selection overlay takes its box from the stage, which owns the drag state; drag-time changes go through those inputs. This fix does that.
