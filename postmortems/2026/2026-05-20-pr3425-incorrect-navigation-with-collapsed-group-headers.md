---
pr: 3425
title: "fix(soup): incorrect navigation with collapsed group headers"
date: 2026-05-20
area: "soup"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/create-soup-state.ts"
severity: user-facing
source: enriched
---

# fix(soup): incorrect navigation with collapsed group headers

[#3425](https://github.com/macro-inc/macro/pull/3425), merged 2026-05-20.

## Symptom

Keyboard navigation could land on hidden rows when groups in the unified list were collapsed.

## Root cause

`create-soup-state.ts` did not consistently apply the same visibility check during index traversal and initial focus selection.

## Fix

Add a shared `shouldSkipRow` predicate for collapsed children and optionally skipped group headers. Use it when entering the list and while stepping through rows, retaining the last valid index.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
