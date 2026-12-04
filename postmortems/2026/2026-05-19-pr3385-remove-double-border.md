---
pr: 3385
title: "fix(split header): remove double border"
date: 2026-05-19
area: "split header"
crates: []
paths:
  - "js/app/packages/app/component/split-layout/components/SplitHeader.tsx"
severity: user-facing
source: enriched
---

# fix(split header): remove double border

[#3385](https://github.com/macro-inc/macro/pull/3385), merged 2026-05-19.

## Symptom

The split header displayed a double border.

## Root cause

The header wrapper in `js/app/packages/app/component/split-layout/components/SplitHeader.tsx` drew its own bottom border.

## Fix

Remove the bottom border classes from the `SplitHeader` wrapper. This eliminates the duplicate line.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
