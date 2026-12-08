---
pr: 14273
title: "fix(pptx-engine): color value-axis labels by their number format's color section (MACRO-7959)"
date: 2026-12-06
area: "pptx-engine"
crates:
  - "pptx_engine"
paths:
  - "crates/pptx_engine/src/chart/numfmt.rs"
  - "crates/pptx_engine/src/chart/ticks.rs"
  - "crates/pptx_engine/src/chart/test.rs"
severity: user-facing
source: written
---

# fix(pptx-engine): color value-axis labels by their number format's color section (MACRO-7959)

[#14273](https://github.com/macro-inc/macro/pull/14273).

## Symptom

A chart whose value axis uses an accounting format with `[Red]` negatives showed its negative labels in black. PowerPoint and LibreOffice show them in red.

## Root cause

`chart/numfmt.rs` parsed bracketed tags but threw color tags away ("Colors and other tags"), so nothing downstream could use them.

## Fix

A format section keeps its color. `numfmt::color` returns it for the section a value selects, and value-axis tick labels are drawn in that color.

## How it was found

The MACRO-7959 triage of the worst non-text slides. On one budget slide, the only remaining difference after the background fix was the color of the negative axis labels.

## Prevention

Unit tests cover section selection and the named and numbered colors. A render test checks that negative axis labels come out red.

## Prior art

No earlier fix or postmortem touches number-format colors. #13912 and #14026 changed `numfmt` visibility and per-point format codes, not colors.
