---
pr: 5212
title: "fix(ai): stop reallocating the whole stream buffer on every emitted character"
date: 2026-07-27
area: "ai"
crates:
  - "web"
paths:
  - "apps/web/src/lib/core/component/AI/util/stream/bufferedStream.test.ts"
  - "apps/web/src/lib/core/component/AI/util/stream/bufferedStream.ts"
severity: user-facing
source: backfilled
---

# fix(ai): stop reallocating the whole stream buffer on every emitted character

[#5212](https://github.com/macro-inc/macro/pull/5212), merged 2026-07-27.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Fixes bufferedStream's O(n^2) output buffering (an O(n) array copy on every emitted character) that made long AI responses render progressively slower, most noticeably near the end of a long chat (macro-2039).

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/core/component/AI/util/stream/bufferedStream.test.ts`

## Prior art

_not recorded_
