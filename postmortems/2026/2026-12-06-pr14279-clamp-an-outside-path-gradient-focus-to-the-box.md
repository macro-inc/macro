---
pr: 14279
title: "fix(pptx-engine): clamp an outside path-gradient focus to the box edge, as LibreOffice does (MACRO-7959)"
date: 2026-12-06
area: "pptx-engine"
crates:
  - "pptx_engine"
paths:
  - "crates/pptx_engine/src/render/paint.rs"
  - "crates/pptx_engine/src/render/paint/test.rs"
  - "crates/pptx_engine/tests/corpus/baseline.json"
severity: user-facing
source: written
---

# fix(pptx-engine): clamp an outside path-gradient focus to the box edge, as LibreOffice does (MACRO-7959)

[#14279](https://github.com/macro-inc/macro/pull/14279).

## Symptom

Theme backgrounds built from a radial "spotlight" gradient rendered as a dull, nearly flat wash, with no light spot at the top centre. Boxes with the same kind of gradient showed the same problem.

## Root cause

The circle path gradient's `fillToRect` focus can lie outside the box (`t="-80000" b="180000"`). `gradient_paint` in `render/paint.rs` centred the circle there and sized it to the farthest corner, so only the gradient's outer stops reached the slide. LibreOffice, our reference, clamps the focus to the box edge and spans half the diagonal.

## Fix

For a focus outside the box, the centre is clamped to the box and the circle spans half its diagonal. A focus inside the box is unchanged. The code notes that this follows LibreOffice because there is no PowerPoint reference yet.

## How it was found

The colour-difference (CIEDE2000) ranking added in #14275. Among slides whose structure already matched (SSIM ≥ 0.85), `backgrounds` #10 had the highest ΔE (7.0).

## Prevention

A unit test covers the centred, corner, and outside foci. The corpus baseline records the 12 slides that changed. The ΔE score now catches this kind of colour-only change, which SSIM missed.

## Prior art

No earlier fix or postmortem touches path-gradient geometry. #14273, which fixed number-format label colours, is the other colour-only defect that SSIM didn't catch and that led to the ΔE score.
