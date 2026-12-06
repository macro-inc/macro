---
pr: 727
title: "fix: Add suspense boundaries"
date: 2025-12-19
area: "repo"
crates: []
paths:
  - "js/app/packages/app/component/split-layout/SplitLayout.tsx"
severity: user-facing
source: enriched
---

# fix: Add suspense boundaries

[#727](https://github.com/macro-inc/macro/pull/727), merged 2025-12-19.

## Symptom

Virtual lists in blocks could go blank. Closing a split could also leave a split panel with an undefined handle.

## Root cause

`SplitLayoutContainer` in `js/app/packages/app/component/split-layout/SplitLayout.tsx` asserted that `getSplit(id)` returned a handle during panel rendering. The dynamic block mount and panel also lacked local suspense boundaries.

## Fix

`SplitLayoutContainer` gates panel creation on a live split handle and wraps the panel in `Suspense`. `SplitPanel` puts its dynamic block mount inside another `Suspense` boundary.

## How it was found

_not recorded_

## Prevention

The render guard in `SplitLayout.tsx` requires a split handle before creating a panel.

## Prior art

None found.
