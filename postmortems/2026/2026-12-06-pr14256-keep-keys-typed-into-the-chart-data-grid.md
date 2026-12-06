---
pr: 14256
title: "fix(pptx): keep keys typed into the chart data grid before its editor takes focus"
date: 2026-12-06
area: "pptx"
crates:
  - "apps/web"
paths:
  - "apps/web/src/features/block-spreadsheet/primitives/create-grid-controller.ts"
  - "apps/web/src/features/block-pptx/primitives/create-chart-sheet-sync.ts"
  - "apps/web/src/features/block-pptx/views/chart-data-panel.tsx"
severity: user-facing
source: written
---

## Symptom

Typing a series name into a new chart's data grid right after it opened
could keep only the last letters: "Revenue" arrived as "ue".

## Root cause

Two places dropped early keys. The grid opens a cell editor on the first
printable key, but the editor's input takes focus a moment later; keys in
between reach the grid again, and the grid ignored a printable key while a
cell was already being edited. The chart panel also kept the grid
read-only until the sheet's first calculation finished, so keys typed
before then went nowhere.

## Fix

A printable key that reaches the grid while a cell is being edited is
appended to the draft. The chart panel no longer blocks typing: if cells
were typed before the first calculation settles, the sync compares against
the workbook as it was opened and sends them.

## How it was found

A repeat run of the ribbon browser tests failed 1 in 3 with the series name
cut short.

## Prevention

`create-grid-controller.test.ts` types a word with every key reaching the
grid and expects the whole draft. `create-chart-sheet-sync.test.ts` sends a
cell typed before the first calculation settles.

## Prior art

#14066: keys typed while slide text editing starts went to the wrong
handlers; the input now takes the keyboard as soon as an edit is about to
start. #13588 and #13918: focus and early presses during a text box's first
layout load. Same race class, here in the spreadsheet grid.
