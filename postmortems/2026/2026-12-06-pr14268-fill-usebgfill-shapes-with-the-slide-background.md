---
pr: 14268
title: "fix(pptx-engine): fill useBgFill shapes with the slide background (MACRO-7959)"
date: 2026-12-06
area: "pptx-engine"
crates:
  - "pptx_engine"
paths:
  - "crates/pptx_engine/src/model/shape.rs"
  - "crates/pptx_engine/src/model/shape/test.rs"
  - "crates/pptx_engine/tests/corpus/baseline.json"
severity: user-facing
source: written
---

# fix(pptx-engine): fill useBgFill shapes with the slide background (MACRO-7959)

[#14268](https://github.com/macro-inc/macro/pull/14268).

## Symptom

On every slide of one deck, a master freeform that should cut a white wave across a colored title banner was missing, so the banner showed its flat bottom edge.

## Root cause

The shape is `<p:sp useBgFill="1">` with no fill of its own. ECMA-376 Part 1, §19.3.1.43 fills such a shape with the slide background. Fill resolution in `model/shape.rs` never read the attribute, so it fell through to the style matrix and found nothing.

## Fix

A shape with `useBgFill` takes `background_fill(ctx)`, the background of the slide it is drawn on, before any `spPr` or style fill.

## How it was found

The MACRO-7959 triage of the worst non-text slides against the LibreOffice references. Its biggest cluster was four slides of the same deck that all differed at the banner's edge.

## Prevention

A unit test in `model/shape/test.rs` checks that the attribute beats a `fillRef`. The corpus baseline records the 13 slides that improved.

## Prior art

No earlier fix, postmortem or engine commit mentions `useBgFill`. The nearest is [#14022](https://github.com/macro-inc/macro/pull/14022), another spec attribute (`spcFirstLastPara`) that the engine had never read; it was found by the same corpus triage.
