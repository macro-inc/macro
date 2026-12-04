---
pr: 5100
title: "fix(dynamic-ui): wrap long stat labels instead of clipping"
date: 2026-08-05
area: "dynamic-ui"
crates:
  - "web"
paths:
  - "apps/web/src/features/dynamic-ui/core/Layout.tsx"
  - "apps/web/src/features/dynamic-ui/widgets/Stat.tsx"
severity: user-facing
source: backfilled
---

# fix(dynamic-ui): wrap long stat labels instead of clipping

[#5100](https://github.com/macro-inc/macro/pull/5100), merged 2026-08-05.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Adds `break-words` to the Stat widget's label so single-word uppercase labels wrap instead of getting clipped when squeezed by the Row layout's min-w-0/flex-1 children (macro-2583).

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
