---
pr: 8369
title: "fix(ai-editing): let move place images and other decorator blocks"
date: 2026-10-20
area: "ai-editing"
crates:
  - "ai-editing-worker"
paths:
  - "services/ai-editing-worker/src/ai-editing/ai-toolkit/blocks.test.ts"
  - "services/ai-editing-worker/src/ai-editing/ai-toolkit/blocks.ts"
  - "services/ai-editing-worker/src/ai-editing/doc/doc.test.ts"
  - "services/ai-editing-worker/src/ai-editing/doc/doc.ts"
severity: user-facing
source: enriched
---

# fix(ai-editing): let move place images and other decorator blocks

[#8369](https://github.com/macro-inc/macro/pull/8369), merged 2026-10-20.

## Symptom

An AI edit could fail with `No block-level node` when moving an image, divider, or video or placing another block beside it.

## Root cause

`moveNode` used block resolution that accepted only `ElementNode` instances.

## Fix

`doc.ts` uses the existing `anchor` and `place` logic to move decorator nodes and use them as targets. `blocks.ts` drops the unused move helpers.

## How it was found

A production section reorder spent much of its run retrying and recreating an image.

## Prevention

`doc.test.ts` covers moving an image and moving blocks before and after it.

## Prior art

None found.
