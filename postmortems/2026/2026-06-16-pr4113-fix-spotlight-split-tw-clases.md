---
pr: 4113
title: "fix(split): fix spotlight split tw clases"
date: 2026-06-16
area: "split"
crates: []
paths:
  - "js/app/packages/app/component/split-layout/components/SplitPanel.tsx"
severity: user-facing
source: enriched
---

# fix(split): fix spotlight split tw clases

[#4113](https://github.com/macro-inc/macro/pull/4113), merged 2026-06-16.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Move the `relative` class into the non-Spotlight branch in `SplitPanel.tsx`, alongside `size-full`. This limits those layout classes to ordinary split panels.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
