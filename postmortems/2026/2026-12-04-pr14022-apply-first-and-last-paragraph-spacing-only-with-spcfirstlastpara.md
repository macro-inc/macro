---
pr: 14022
title: "fix(pptx-engine): apply first and last paragraph spacing only with spcFirstLastPara (MACRO-7945)"
date: 2026-12-04
area: "pptx-engine"
crates:
  - "pptx_engine"
paths:
  - "crates/pptx_engine/src/model/text.rs"
  - "crates/pptx_engine/src/model/text/types.rs"
  - "crates/pptx_engine/src/render/text.rs"
  - "crates/pptx_engine/src/render/text/test.rs"
  - "crates/pptx_engine/tests/corpus/baseline.json"
severity: user-facing
source: written
---

# fix(pptx-engine): apply first and last paragraph spacing only with spcFirstLastPara (MACRO-7945)

[#14022](https://github.com/macro-inc/macro/pull/14022), merged 2026-12-04.

## Symptom

Text anchored to the bottom or middle of a shape or table cell sat too high when its last paragraph had space after it. In one deck, bottom-anchored cells with 9 pt space after sat 9 pt high.

## Root cause

The layout in `render/text.rs` always added the last paragraph's `spcAft` to the content height and never read `a:bodyPr@spcFirstLastPara`. ECMA-376 Part 1, §21.1.2.1.1 makes the first paragraph's space before and the last paragraph's space after apply only when that attribute is set; it is false by default. The first space before was already dropped, but by a hard-coded rule.

## Fix

`BodyProps::spc_first_last` is parsed through the body-property inheritance chain. Layout now applies the first space before and the last space after only when it is set.

## How it was found

The MACRO-7945 triage of corpus slides scoring under 0.8 SSIM against the LibreOffice references. Reading the cell XML of the table slides showed bottom anchors with space after on every cell.

## Prevention

A unit test in `render/text/test.rs` checks content height and the bottom-anchored baseline with and without the attribute. The corpus baseline records the 34 slides that moved.

## Prior art

None found.
