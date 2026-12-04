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
source: enriched
---

# fix(ai): stop reallocating the whole stream buffer on every emitted character

[#5212](https://github.com/macro-inc/macro/pull/5212), merged 2026-07-27.

## Symptom

Long AI responses rendered progressively more slowly as they streamed.

## Root cause

`bufferedStream.ts` copied the entire accumulated output array for every character, making total allocation work quadratic.

## Fix

The stream appends to a shared buffer in place and updates readers without allocating a new array per character. This keeps append work proportional to the emitted text.

## How it was found

_not recorded_

## Prevention

`apps/web/src/lib/core/component/AI/util/stream/bufferedStream.test.ts` verifies that emitted characters reuse the same output array.

## Prior art

None found.
