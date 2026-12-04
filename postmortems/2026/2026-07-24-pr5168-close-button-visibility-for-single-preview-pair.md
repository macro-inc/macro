---
pr: 5168
title: "Fix close button visibility for single Preview Pair splits"
date: 2026-07-24
area: "unknown"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/split-layout/components/SplitHeader.tsx"
severity: user-facing
source: enriched
---

# Fix close button visibility for single Preview Pair splits

[#5168](https://github.com/macro-inc/macro/pull/5168), merged 2026-07-24.

## Symptom

The close button appeared when a preview pair was the only open logical split.

## Root cause

`SplitHeader.tsx` counted the controller and viewer as two independently closable splits.

## Fix

The header subtracts one slot per preview pair before checking for multiple splits. A lone preview pair now follows the same close-button rule as a lone split.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
