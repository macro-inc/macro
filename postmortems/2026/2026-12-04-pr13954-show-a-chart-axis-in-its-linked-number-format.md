---
pr: 13954
title: "fix(pptx_engine): show a chart axis in its linked number format"
date: 2026-12-04
area: "pptx_engine"
crates:
  - "crates/pptx_engine"
paths:
  - "crates/pptx_engine/src/render/chart/model.rs"
  - "crates/pptx_engine/src/render/chart/plot.rs"
  - "crates/pptx_engine/src/render/chart/radar.rs"
  - "crates/pptx_engine/src/render/chart/test.rs"
  - "crates/pptx_engine/tests/corpus/baseline.json"
  - "postmortems/2026/2026-12-04-pr13954-show-a-chart-axis-in-its-linked-number-format.md"
severity: user-facing
source: written
---

# fix(pptx_engine): show a chart axis in its linked number format

[#13954](https://github.com/macro-inc/macro/pull/13954), merged 2026-12-04.

## Symptom

Chart value axes in real decks read `15000000` where PowerPoint shows `$15,000,000`, and axes formatted `0.0` lost their decimal (`135` for `135.0`).

## Root cause

For an axis whose `c:numFmt` is `sourceLinked="1"`, `render/chart/plot.rs` skipped the axis's own `formatCode` and took the first series' source format, usually `General`. PowerPoint writes the linked cells' format into that `formatCode` and displays it.

## Fix

`NumFmt::axis_code` returns the axis's `formatCode` unless it is a linked `General`, which still defers to the data. Value, category, date and radar axes use it.

## How it was found

Triage of the corpus slides scoring under 0.8 SSIM against LibreOffice references (MACRO-7945).

## Prevention

A unit test for linked and unlinked formats, and the fidelity baseline now records the three corpus slides at their higher scores, so a return of the bug shows as a regression.

## Prior art

None found: no earlier postmortem or fix touches chart number formats.
