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
source: backfilled
---

# fix(ai-editing): let move place images and other decorator blocks

[#8369](https://github.com/macro-inc/macro/pull/8369), merged 2026-10-20.

## Symptom

_not recorded_

## Root cause

`editor.move` only resolved ElementNodes, so moving an image, divider, or video — or moving anything after/before one — failed with `No block-level node`. A prod section reorder spent ~40s of its 55s in coder retries that recreated the image by hand.

## Fix

`moveNode` resolves and places nodes with the same `anchor()`/`place()` the insert path already uses for decorator blocks. The now-unused `$moveBlock`, `$appendBlock`, and `$prependBlock` helpers are removed. Regression test in `doc.test.ts`.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `services/ai-editing-worker/src/ai-editing/ai-toolkit/blocks.test.ts`
- `services/ai-editing-worker/src/ai-editing/doc/doc.test.ts`

## Prior art

_not recorded_
