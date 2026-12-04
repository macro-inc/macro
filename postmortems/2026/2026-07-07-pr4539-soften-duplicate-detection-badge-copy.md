---
pr: 4539
title: "fix(tasks): soften duplicate-detection badge copy"
date: 2026-07-07
area: "tasks"
crates: []
paths:
  - "js/app/packages/block-md/component/TaskDuplicateMatches.tsx"
severity: user-facing
source: backfilled
---

# fix(tasks): soften duplicate-detection badge copy

[#4539](https://github.com/macro-inc/macro/pull/4539), merged 2026-07-07.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

The task duplicate-match pill (`TaskDuplicateMatchPill` in `TaskDuplicateMatches.tsx`) labels itself "Duplicate Detected" in confident red/failure styling. The underlying matcher works off title similarity alone and can false-positive on short or generic titles, so the label overstates its own confidence. The pill's own tooltip already says "Possible duplicate tasks" — this change aligns the visible label with that same, more accurate framing ("Possible duplicate").

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
