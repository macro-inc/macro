---
pr: 7933
title: "fix(view-shell): start secondary splits without navigation"
date: 2026-10-12
area: "view-shell"
crates:
  - "web"
paths:
  - "apps/web/src/components/view-shell/ViewShell.test.tsx"
  - "apps/web/src/components/view-shell/ViewShell.tsx"
severity: user-facing
source: backfilled
---

# fix(view-shell): start secondary splits without navigation

[#7933](https://github.com/macro-inc/macro/pull/7933), merged 2026-10-12.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

- Added `handle.isFirst()` check to `SplitPanelContext` to distinguish primary from secondary splits
- Modified `ViewShell.Root` to detect secondary splits using `untrack(panel.handle.isFirst)` and skip preference binding for them
- Secondary splits now initialize with navigation collapsed (`createSignal(secondarySplit)`) instead of reading the saved preference
- Updated JSDoc for `asidePreferenceKey` to clarify that only the first split uses the preference
- Added test case verifying secondary splits open collapsed and don't affect the preference when reopened
- Fixed type casting in existing test to use `as unknown as` for proper TypeScript handling

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/components/view-shell/ViewShell.test.tsx`

## Prior art

_not recorded_
