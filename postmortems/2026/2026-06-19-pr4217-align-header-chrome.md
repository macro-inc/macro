---
pr: 4217
title: "fix(ios): align header chrome"
date: 2026-06-19
area: "ios"
crates: []
paths:
  - "js/app/packages/app/component/split-layout/components/SplitHeader.tsx"
severity: user-facing
source: enriched
---

# fix(ios): align header chrome

[#4217](https://github.com/macro-inc/macro/pull/4217), merged 2026-06-19.

## Symptom

The mobile split header was misaligned with the safe area.

## Root cause

`SplitHeader` was absolutely positioned on mobile without a top safe-area offset.

## Fix

`js/app/packages/app/component/split-layout/components/SplitHeader.tsx` sets the mobile top offset to `--safe-top`. The header aligns with the safe-area boundary.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
