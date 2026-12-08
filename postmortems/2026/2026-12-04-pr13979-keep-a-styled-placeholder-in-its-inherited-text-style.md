---
pr: 13979
title: "fix(pptx_engine): keep a styled placeholder in its inherited text style"
date: 2026-12-04
area: "pptx_engine"
crates:
  - "crates/pptx_engine"
paths:
  - "crates/pptx_engine/src/model/text.rs"
  - "crates/pptx_engine/src/model/shape/test.rs"
  - "crates/pptx_engine/tests/corpus/baseline.json"
  - "postmortems/2026/2026-12-04-pr13979-keep-a-styled-placeholder-in-its-inherited-text-style.md"
severity: user-facing
source: written
---

# fix(pptx_engine): keep a styled placeholder in its inherited text style

[#13979](https://github.com/macro-inc/macro/pull/13979), merged 2026-12-04.

## Symptom

A title on a real deck rendered white on its white fill, so the slide looked untitled. PowerPoint and LibreOffice show it in the master's title color.

## Root cause

`model/text.rs` inserted the shape style's `fontRef` run properties right after the shape's own list style, above the layout and master placeholder styles. For ordinary shapes that is right (the style's text color beats the master's `otherStyle`), but a placeholder keeps its inherited title or body style; the title's `fontRef` of `lt1` won over the master title color.

## Fix

For placeholders, `fontRef` is applied after every inherited list style, so it only fills properties they leave unset. Other shapes are unchanged.

## How it was found

Triage of the corpus slides scoring under 0.8 SSIM against LibreOffice references (MACRO-7945).

## Prevention

`placeholder_styles_beat_font_ref` covers a styled title placeholder; the fidelity baseline records the corpus slide at its higher score.

## Prior art

None found: no earlier postmortem or fix covers text style inheritance order.
