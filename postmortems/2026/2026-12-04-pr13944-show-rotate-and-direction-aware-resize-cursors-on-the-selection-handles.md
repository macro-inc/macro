---
pr: 13944
title: "fix(pptx): show rotate and direction-aware resize cursors on the selection handles"
date: 2026-12-04
area: "pptx"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-pptx/core/cursors.ts"
  - "apps/web/src/features/block-pptx/core/cursors.test.ts"
  - "apps/web/src/features/block-pptx/components/selection-overlay.tsx"
  - "apps/web/src/features/block-pptx/views/pptx-editor.tsx"
  - "apps/web/src/features/block-pptx/browser-test/pptx-cursors.browser.e2e.ts"
  - "apps/web/src/features/block-pptx/browser-test/README.md"
  - "docs/agent-guide/documents.md"
severity: user-facing
source: written
---

# fix(pptx): show rotate and direction-aware resize cursors on the selection handles

[#13944](https://github.com/macro-inc/macro/pull/13944), merged 2026-12-04.

## Symptom

In the presentation editor the rotation handle showed the grab hand, resize handles kept their
unrotated arrows on a rotated shape, and a drag that left its handle fell back to the default arrow.

## Root cause

`selection-overlay.tsx` gave the rotation handle `cursor-grab` (there is no CSS rotate cursor) and
each resize handle `${handle}-resize`, a fixed direction that ignores the box's rotation. The stage
had no cursor for a handle drag in progress.

## Fix

`core/cursors.ts` adds the curved-arrow `ROTATE_CURSOR` (as the Figma and Illustrator blocks draw it)
and `resizeCursor(handle, rotation)`, the two-headed arrow nearest the handle's on-screen direction.
The overlay uses them, and the stage keeps the dragged handle's cursor.

## How it was found

Product feedback while testing the editor.

## Prevention

`core/cursors.test.ts` pins the direction mapping, and `pptx-cursors.browser.e2e.ts` checks the
computed cursors on hover, on a rotated shape and during a drag.

## Prior art

None for this bug. The Figma (`block-fig/views/viewer-canvas.tsx`, `076dba81e8f`) and Illustrator
(`block-ai/primitives/create-canvas-gestures.ts`) blocks already had the same rotate cursor.
