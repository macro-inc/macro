---
pr: 727
title: "fix: Add suspense boundaries"
date: 2025-12-19
area: "repo"
crates: []
paths:
  - "js/app/packages/app/component/split-layout/SplitLayout.tsx"
severity: user-facing
source: backfilled
---

# fix: Add suspense boundaries

[#727](https://github.com/macro-inc/macro/pull/727), merged 2025-12-19.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

This seems to fix the issue with `VList` in Blocks going blank

Also, adds a `Show` for rendering a `SplitPanel` because otherwise the `handle` passed to `SplitPanel` could be undefined after closing a split. I think it's a weird `Suspense` bug

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
