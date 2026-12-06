---
pr: 13912
title: "fix(pptx): edit chart data in the embedded workbook's cells (MACRO-8010)"
date: 2026-12-04
area: "pptx"
crates:
  - "pptx_engine"
  - "web"
paths:
  - "Cargo.lock"
  - "apps/web/src/lib/core/pptx-engine/types.ts"
  - "crates/pptx_engine/Cargo.toml"
  - "crates/pptx_engine/README.md"
  - "crates/pptx_engine/src/edit.rs"
  - "crates/pptx_engine/src/edit/chart.rs"
  - "crates/pptx_engine/src/edit/chart_cells.rs"
  - "crates/pptx_engine/src/edit/chart_data.rs"
  - "crates/pptx_engine/src/edit/chart_sheet.rs"
  - "crates/pptx_engine/src/edit/chart_sheet_test.rs"
  - "crates/pptx_engine/src/edit/chart_test.rs"
  - "crates/pptx_engine/src/edit/chart_workbook.rs"
  - "crates/pptx_engine/src/inspect.rs"
  - "crates/pptx_engine/src/render/chart.rs"
  - "crates/pptx_engine/src/render/chart/dlabel.rs"
  - "crates/pptx_engine/src/render/chart/legend.rs"
  - "crates/pptx_engine/src/render/chart/model.rs"
  - "crates/pptx_engine/src/render/chart/parse.rs"
  - "crates/pptx_engine/src/render/chart/summary.rs"
  - "crates/pptx_engine/src/render/chart/table.rs"
  - "postmortems/2026/2026-12-04-pr13912-edit-chart-data-in-the-embedded-workbook-s-cells.md"
severity: user-facing
source: written
---

# fix(pptx): edit chart data in the embedded workbook's cells (MACRO-8010)

[#13912](https://github.com/macro-inc/macro/pull/13912), merged 2026-12-04.

## Symptom

Applying Edit chart data to an imported chart wiped the chart's embedded
workbook: formulas, an unplotted totals row and rich-text labels were gone,
and a workbook laid out with series in rows was rewritten into columns. The
editor showed raw floats such as 1.5249999999999975.

## Root cause

`setChartData` treated the op payload as the data and the workbook as a
copy. `chart_data::rewrite` gave every series new formulas in a fixed column
layout, and `chart_workbook::update` replaced the sheet's whole
`sheetData`. The chart parser also ignored `c:pt/@formatCode`, where
PowerPoint keeps a point's number format when the cache's own says General.

## Fix

The workbook is now the data, as in PowerPoint. `edit/chart_cells.rs` follows
the series' formulas, in rows or columns, and writes only the cells whose
value differs from what the chart showed. It grows ranges into free cells
and refuses to overwrite other data. Then it reads every cache back from the
cells. `edit/chart_sheet.rs` patches single cells and keeps every other cell
and part. The parser reads point formats, and outlines expose them.

## How it was found

A user report of the Edit chart data dialog on a sample deck, then reading
the deck's chart part and embedded workbook.

## Prevention

Engine tests build a synthetic workbook with the same shape: series in rows,
formulas, a totals row, rich text, accounting formats and noisy caches. They
check that an edit leaves untouched cells byte for byte, and they cover
overwriting a formula, growing, shrinking, collisions, tables and the corpus
round trip.

## Prior art

None found.
