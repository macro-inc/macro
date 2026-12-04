---
pr: 8308
title: "fix(pdf): restore signature drawing and stable dialog placement"
date: 2026-10-19
area: "pdf"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/block-pdf/component/placeables/Signature.test.tsx"
  - "apps/web/src/features/block-pdf/component/placeables/Signature.tsx"
  - "docs/agent-guide/documents.md"
severity: user-facing
source: backfilled
---

# fix(pdf): restore signature drawing and stable dialog placement

[#8308](https://github.com/macro-inc/macro/pull/8308), merged 2026-10-19.

## Symptom

_not recorded_

## Root cause

The PDF signature editor stretched a 400 × 100 canvas across the dialog
without resizing its backing bitmap. Pointer coordinates fell outside the
bitmap, so dragging often produced no signature. The opening animation also
overrode the dialog's centering transform and caused a visible jump.

## Fix

- Keep the editor within the PDF pane and match the canvas bitmap to its
  displayed size and device pixel ratio, preserving strokes on resize.
- Center the dialog independently of its opening animation.
- Save the drawn signature before closing, discard cancelled drafts, and
  disable confirmation until a stroke is drawn.
- Add regression coverage and document signature creation in the app guide.

Browser screenshots (private tailnet access):
[desktop drawing](http://100.118.55.19:8717/drawing-desktop.png),
[phone touch drawing](http://100.118.55.19:8717/drawing-phone.png),
[tablet dark mode](http://100.118.55.19:8717/drawing-tablet-dark.png).

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/block-pdf/component/placeables/Signature.test.tsx`

## Prior art

_not recorded_
