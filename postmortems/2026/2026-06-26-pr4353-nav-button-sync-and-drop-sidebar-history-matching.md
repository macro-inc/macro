---
pr: 4353
title: "fix(split-layout): nav button sync and drop sidebar history matching"
date: 2026-06-26
area: "split-layout"
crates: []
paths:
  - "js/app/packages/app/component/app-sidebar/sidebar.tsx"
  - "js/app/packages/app/component/split-layout/components/PopoverSplitRenderer.tsx"
  - "js/app/packages/app/component/split-layout/history.ts"
  - "js/app/packages/app/component/split-layout/layoutManager.ts"
severity: user-facing
source: backfilled
---

# fix(split-layout): nav button sync and drop sidebar history matching

[#4353](https://github.com/macro-inc/macro/pull/4353), merged 2026-06-26.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Two split-layout navigation fixes. The in-app back/forward buttons no longer go stale after a URL-driven layout rebuild — `canGoBack`/`canGoForward` re-resolve the current split instead of reading a handle captured at creation. And the sidebar no longer jumps to a prior matching history entry (which scrambled per-split back/forward); it always pushes a fresh entry. Persisting search/filter state across browser back/forward is deferred.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
