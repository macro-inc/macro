---
pr: 14249
title: "fix(pptx-engine): fit downscaled pictures onto the device pixels they cover"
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

# fix(pptx-engine): fit downscaled pictures onto the device pixels they cover

[#14249](https://github.com/macro-inc/macro/pull/14249), merged 2026-12-06.

## Symptom

Pictures drawn well below their size (photos, embedded table previews) looked
slightly blurred, and six corpus slides scored below their baseline SSIM
against the LibreOffice references.

## Root cause

#14102 resampled such pictures once to their drawn size, but placed the result
at rounded edges and took its size from them. The picture moved and stretched
by up to a device pixel, so every fine edge landed between pixels.

## Fix

The fitted raster covers every device pixel the picture touches (floor of the
left edge to ceiling of the right), with the source crop widened by the same
fraction, so each pixel is sampled where the picture lies. The outline still
clips the edges. Still one cached resample, then a copy.

## How it was found

`pptx_corpus score` against the references flagged the slides; scoring each
step of the perf stack placed the drop at #14102.

## Prevention

A unit test pins the covered pixels, the widened crop and the placement. The
baseline is re-recorded, so the score ratchet catches a drop again.

## Prior art

- #14102 (the regression): its PR noted the drop on metafile tables but left
  the baseline SSIM unrecorded, so the ratchet only caught it afterwards.
- #14042: halving before bicubic sampling kept the scores, which pointed at
  placement rather than the filter.
