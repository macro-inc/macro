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
source: enriched
---

# fix: selected entity signal performance enhancements

[#1329](https://github.com/macro-inc/macro/pull/1329), merged 2026-02-04.

## Symptom

Changing selection in Soup drove frequent preview updates.

## Root cause

In `js/app/packages/app/component/Soup.tsx`, the preview directly subscribed to `selectedEntity`.

## Fix

Pass a selection signal throttled to 100 ms into the preview. Simplify the selection dependencies and look up hotkey scope elements through `getScopeElement`.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
