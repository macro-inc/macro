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
source: enriched
---

# fix(split-layout): nav button sync and drop sidebar history matching

[#4353](https://github.com/macro-inc/macro/pull/4353), merged 2026-06-26.

## Symptom

Back and Forward buttons could become stale after a URL-driven layout rebuild. Sidebar navigation could also jump over entries in a split's history.

## Root cause

The button state read a split handle captured before the rebuild, and `navigateToSidebarView` jumped to a matching earlier history entry.

## Fix

Resolve the current split when reading `canGoBack` and `canGoForward`. Sidebar navigation now pushes a fresh entry.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
