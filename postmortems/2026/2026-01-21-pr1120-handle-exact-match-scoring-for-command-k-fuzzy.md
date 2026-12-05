---
pr: 1120
title: "fix: handle exact match scoring for command k fuzzy library"
date: 2026-01-21
area: "repo"
crates: []
paths:
  - "js/app/packages/core/util/freshSort.test.ts"
  - "js/app/packages/core/util/freshSort.ts"
severity: user-facing
source: enriched
---

# fix: handle exact match scoring for command k fuzzy library

[#1120](https://github.com/macro-inc/macro/pull/1120), merged 2026-01-21.

## Symptom

Command-menu ranking boosts did not affect exact fuzzy matches.

## Root cause

In `core/util/freshSort.ts`, exact matches scored `Infinity`, which was also included when computing the maximum score for normalization.

## Fix

Derive the maximum from finite scores and substitute a finite score for exact matches before normalization. Validate that normalization inputs are finite and that the maximum is positive.

## How it was found

_not recorded_

## Prevention

Add regression cases in `core/util/freshSort.test.ts` for finite exact-match scores and channel boosts when all candidates match exactly.

## Prior art

None found.
