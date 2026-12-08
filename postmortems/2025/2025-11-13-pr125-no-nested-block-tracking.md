---
pr: 125
title: "fix: no nested block tracking"
date: 2025-11-13
area: "repo"
crates: []
paths:
  - "js/app/packages/core/internal/BlockLoader.tsx"
severity: user-facing
source: enriched
---

# fix: no nested block tracking

[#125](https://github.com/macro-inc/macro/pull/125), merged 2025-11-13.

## Symptom

Loading nested blocks triggered block tracking.

## Root cause

In `core/internal/BlockLoader.tsx`, `BlockLoader` entered the tracking branch whenever it received data, including in a nested block.

## Fix

The loader reads `useIsNestedBlock()`. It runs the data-dependent tracking branch only for non-nested blocks.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
