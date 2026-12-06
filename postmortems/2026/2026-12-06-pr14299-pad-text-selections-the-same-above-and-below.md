---
pr: 14299
title: "fix(pptx-engine): pad text selections the same above and below"
date: 2026-12-06
area: "pptx"
crates:
  - "pptx_engine"
paths:
  - "crates/pptx_engine/src/font.rs"
  - "crates/pptx_engine/src/inspect/test.rs"
  - "crates/pptx_engine/src/render/text.rs"
  - "postmortems/2026/2026-12-06-pr14299-pad-text-selections-the-same-above-and-below.md"
severity: user-facing
source: written
---

# fix(pptx-engine): pad text selections the same above and below

[#14299](https://github.com/macro-inc/macro/pull/14299).

## Symptom

A text selection's highlight had slightly more room above the letters than below them ("Slide Title": about 1 px at 100%, more on larger text).

## Root cause

#13943 moved the highlight from the line box to the text, spanning the font's ascent above the baseline and its descent below. The ascent leaves room for accents over the tall letters, while the descent ends just under the descenders, so the two paddings differ by the font's accent room.

## Fix

A line's text top is now the tall lowercase letters' height (the top of the font's `d`, read from its outline; the capital height as fallback) plus the descent: the room over the letters equals the room under the baseline. Rendering does not use it; the corpus baseline is unchanged.

## How it was found

A user report ("selection padding on the top and bottom is ever so slightly not the same"), re-checked in a visual sweep: 4.4 px over vs 5.4 px under on an Arial Bold title, 5.40 vs 5.44 px after.

## Prevention

The engine's text-extent test asserts the room over the letters equals the descent exactly.

## Prior art

[#13943](https://github.com/macro-inc/macro/pull/13943): the highlight follows the font's metrics, not the line model; this keeps that and fixes the padding it left uneven.
