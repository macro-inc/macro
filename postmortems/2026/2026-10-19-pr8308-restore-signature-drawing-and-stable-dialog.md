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
source: enriched
---

# fix(pdf): restore signature drawing and stable dialog placement

[#8308](https://github.com/macro-inc/macro/pull/8308), merged 2026-10-19.

## Symptom

Dragging in the PDF signature dialog could produce no stroke, and the dialog jumped during its opening animation.

## Root cause

`Signature.tsx` stretched a fixed 400 × 100 canvas without resizing its backing bitmap. Its opening animation also overrode the centering transform.

## Fix

`Signature.tsx` sizes the bitmap from displayed dimensions and pixel ratio, preserving strokes on resize. It centers the dialog independently of the animation and requires a stroke before confirming.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/block-pdf/component/placeables/Signature.test.tsx` adds signature dialog regression coverage.

## Prior art

None found.
