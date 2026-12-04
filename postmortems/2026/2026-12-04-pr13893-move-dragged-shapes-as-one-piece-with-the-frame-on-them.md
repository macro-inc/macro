---
pr: 13893
title: "fix(pptx): move dragged shapes as one piece with the frame on them"
date: 2026-12-04
area: "pptx"
crates:
  - "web"
  - "pptx_engine"
paths:
  - "apps/web/src/features/block-pptx/browser-test/README.md"
  - "apps/web/src/features/block-pptx/browser-test/pptx-drag.browser.e2e.ts"
  - "apps/web/src/features/block-pptx/components/slide-stage.tsx"
  - "apps/web/src/features/block-pptx/context/pptx-editor-context.tsx"
  - "apps/web/src/features/block-pptx/core/geometry.test.ts"
  - "apps/web/src/features/block-pptx/core/geometry.ts"
  - "apps/web/src/features/block-pptx/primitives/create-master-view.ts"
  - "apps/web/src/features/block-pptx/primitives/create-slide-editor.ts"
  - "apps/web/src/features/block-pptx/queries/presentation-engine.ts"
  - "apps/web/src/features/block-pptx/views/pptx-editor.tsx"
  - "apps/web/src/lib/core/pptx-engine/client.ts"
  - "apps/web/src/lib/core/pptx-engine/pptx.worker.ts"
  - "apps/web/src/lib/core/pptx-engine/protocol.ts"
  - "apps/web/src/lib/core/pptx-engine/wasm-module.ts"
  - "crates/pptx_engine/src/edit.rs"
  - "crates/pptx_engine/src/edit/test.rs"
  - "crates/pptx_engine/src/wasm.rs"
severity: user-facing
source: written
---

# fix(pptx): move dragged shapes as one piece with the frame on them

[#13893](https://github.com/macro-inc/macro/pull/13893), merged 2026-12-04.

## Symptom

Dragging a picture on a slide showed it distorted and drawn twice, and the
selection frame and handles stayed at the picture's old place (reaching below
the slide) while the picture moved.

## Root cause

During a move the overlay drew the frame on the shape's outline box, which
only changes once the edit is applied, and suppressed the moving preview
once a layer existed. The stage redrew a full-slide backdrop and layer on one
canvas on every pointer move, and layer renders were not sequenced: one that
landed after the drag ended or after the committed render reinstalled stale
pixels with a stale offset. Resize and rotate had no layer at all.

## Fix

The dragged shape is a second canvas, drawn once per bitmap and carried by a
CSS transform from its box to the drag's box (move, resize, rotate); the
frame is drawn on that same box, including while the edit is being applied.
Layer renders carry a generation and are dropped once stale; the committed
render replaces the layer in one update. A resize re-renders the layer at the
new size through a new engine call (`renderLayerAfter`, which renders on a
clone with the edit applied), once per frame, latest wins, so text reflows.

## How it was found

User report with a screenshot of slide 8 of a sample deck; reproduced in the
browser fixture by screenshotting mid-drag.

## Prevention

`pptx-drag.browser.e2e.ts` samples the stage mid-drag: the frame is the box
the layer's transform carries the shape to, the slide canvas where the shape
started matches the engine's render without it, a resized text box is
re-rendered unscaled, pointer handlers stay under 16 ms with no long tasks,
and the committed render matches a fresh one.

## Prior art

None found for this bug; PR #7519 lifted the dragged layer onto its own
surface in the Figma viewer, the same approach.
