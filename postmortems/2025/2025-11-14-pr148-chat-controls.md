---
pr: 148
title: "fix chat controls"
date: 2025-11-14
area: "unknown"
crates: []
paths:
  - "js/app/packages/core/component/AI/component/input/ToolsetSelector.tsx"
  - "js/app/packages/core/component/AI/component/input/useChatInput.tsx"
  - "js/app/packages/core/component/FormControls/Button.tsx"
  - "js/app/packages/core/component/FormControls/DropdownMenu.tsx"
  - "js/app/packages/core/component/FormControls/SegmentControls.tsx"
severity: user-facing
source: enriched
---

# fix chat controls

[#148](https://github.com/macro-inc/macro/pull/148), merged 2025-11-14.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

`ToolsetSelector.tsx` defines Ask and Agent options and supplies tooltip descriptions to the mode controls. `SegmentControls.tsx` adds tooltip support for individual segments.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
