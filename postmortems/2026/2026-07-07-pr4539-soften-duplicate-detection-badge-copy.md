---
pr: 4539
title: "fix(tasks): soften duplicate-detection badge copy"
date: 2026-07-07
area: "tasks"
crates: []
paths:
  - "js/app/packages/block-md/component/TaskDuplicateMatches.tsx"
severity: user-facing
source: enriched
---

# fix(tasks): soften duplicate-detection badge copy

[#4539](https://github.com/macro-inc/macro/pull/4539), merged 2026-07-07.

## Symptom

A title-similarity match displayed a definitive “Duplicate Detected” badge even for a false positive.

## Root cause

The label in `TaskDuplicateMatchPill` overstated what the title-only matcher established and differed from the tooltip's wording.

## Fix

`TaskDuplicateMatches.tsx` changes the badge text to “Possible duplicate.” The label now communicates the uncertainty already conveyed by the tooltip.

## How it was found

A user reported a false positive that persisted after adding distinguishing detail to the task.

## Prevention

No new regression test added.

## Prior art

None found.
