---
pr: 1329
title: "fix: selected entity signal performance enhancements"
date: 2026-02-04
area: "repo"
crates: []
paths:
  - "js/app/packages/app/component/Soup.tsx"
  - "js/app/packages/app/component/SoupContext.tsx"
  - "js/app/packages/app/component/UnifiedListView.tsx"
  - "js/app/packages/block-project/component/Block.tsx"
  - "js/app/packages/core/hotkey/hotkeys.ts"
  - "js/app/packages/core/hotkey/state.ts"
  - "js/app/packages/core/hotkey/types.ts"
  - "js/app/packages/core/hotkey/utils.ts"
  - "js/app/packages/core/util/debounce.ts"
severity: user-facing
source: backfilled
---

# fix: selected entity signal performance enhancements

[#1329](https://github.com/macro-inc/macro/pull/1329), merged 2026-02-04.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

- Throttle the selected entity signal that we feed into the Preview.
- Simplify reactive dependencies of selectedEntity signal
- Remove Element refs from Hotkeys.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
