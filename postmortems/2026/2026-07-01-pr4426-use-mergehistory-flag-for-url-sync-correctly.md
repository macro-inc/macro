---
pr: 4426
title: "fix(splits): use mergeHistory flag for url sync correctly"
date: 2026-07-01
area: "splits"
crates: []
paths:
  - "js/app/packages/app/component/split-layout/SplitLayout.tsx"
  - "js/app/packages/app/component/split-layout/tests/layoutManager.test.ts"
severity: user-facing
source: enriched
---

# fix(splits): use mergeHistory flag for url sync correctly

[#4426](https://github.com/macro-inc/macro/pull/4426), merged 2026-07-01.

## Symptom

A split navigation intended to merge history could create a separate browser history entry.

## Root cause

URL sync in `SplitLayout.tsx` did not use the history behavior of the split whose content changed.

## Fix

Identify the affected split by type and content ID. Use its merge-history setting to choose replacement navigation.

## How it was found

_not recorded_

## Prevention

Add the replace-navigation regression case in `js/app/packages/app/component/split-layout/tests/layoutManager.test.ts`.

## Prior art

None found.
