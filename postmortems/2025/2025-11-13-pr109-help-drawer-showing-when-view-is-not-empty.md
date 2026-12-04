---
pr: 109
title: "fix: Help Drawer showing when View is not Empty"
date: 2025-11-13
area: "repo"
crates: []
paths:
  - "js/app/packages/app/component/UnifiedListEmptyState.tsx"
severity: user-facing
source: enriched
---

# fix: Help Drawer showing when View is not Empty

[#109](https://github.com/macro-inc/macro/pull/109), merged 2025-11-13.

## Symptom

A Soup help drawer could show for a tab that had items.

## Root cause

 `EmptyState` in `UnifiedListEmptyState.tsx` called `setShowHelpDrawer` while building the empty-state branches, before the matching view mounted.

## Fix

 `EmptyState` wraps each affected drawer setter in `onMount`. The drawer state is set when the corresponding empty-state branch mounts.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
