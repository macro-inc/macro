---
pr: 2842
title: "fix(ui): frontend pruning"
date: 2026-04-24
area: "ui"
crates: []
paths:
  - "js/app/packages/app/component/MacroJump.tsx"
  - "js/app/packages/app/component/Root.tsx"
  - "js/app/packages/app/component/Visor.tsx"
  - "js/app/packages/app/component/WhichKey.tsx"
  - "js/app/packages/app/component/dock/BasicTierLimit.tsx"
  - "js/app/packages/app/component/dock/Debug.tsx"
  - "js/app/packages/app/component/dock/Dock.tsx"
  - "js/app/packages/app/component/dock/PresentModeGlitch.tsx"
  - "js/app/packages/app/component/paywall/Paywall.tsx"
  - "js/app/packages/app/component/split-layout/components/SplitContainer.tsx"
  - "js/app/packages/app/component/split-layout/registerSplitHotkeys.ts"
  - "js/app/packages/block-md/component/MarkdownPopup.tsx"
  - "js/app/packages/core/component/DocumentBlockContainer.tsx"
  - "js/app/packages/core/component/FormControls/DropdownMenu.tsx"
  - "js/app/packages/core/component/LoadingBlock.tsx"
  - "js/app/packages/core/component/LoadingSpinner.tsx"
  - "js/app/packages/core/component/UuidVisualizer.tsx"
  - "js/app/packages/core/hotkey/tokens.ts"
  - "js/app/packages/core/util/color.ts"
  - "js/app/packages/macro-icons/macro-crop-circle.svg"
  - "js/app/packages/ui/components/BrightJoins.tsx"
  - "js/app/packages/ui/components/GlitchText.tsx"
  - "js/app/packages/ui/index.ts"
severity: user-facing
source: enriched
---

# fix(ui): frontend pruning

[#2842](https://github.com/macro-inc/macro/pull/2842), merged 2026-04-24.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

The patch removes the `MacroJump` implementation. That deleted component managed keyboard jump labels, target visibility, and scroll positioning.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
