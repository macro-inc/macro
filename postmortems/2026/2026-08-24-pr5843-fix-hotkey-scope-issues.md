---
pr: 5843
title: "fix(hotkeys): fix hotkey scope issues"
date: 2026-08-24
area: "hotkeys"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/app-sidebar/sidebar.tsx"
  - "apps/web/src/components/app/split-layout/components/PopoverSplitRenderer.tsx"
  - "apps/web/src/features/block-canvas/component/CanvasController.tsx"
  - "apps/web/src/features/block-channel/component/NewChannelBlockAdapter.tsx"
  - "apps/web/src/features/devtools/HotkeyDebugger.tsx"
  - "apps/web/src/features/next-soup/soup-view/use-soup-navigation-hotkeys.ts"
  - "apps/web/src/features/next-soup/soup-view/use-soup-view-hotkeys.ts"
  - "apps/web/src/lib/core/component/BlockContainer.tsx"
  - "apps/web/src/lib/core/dom-selectors.ts"
  - "apps/web/src/lib/core/hotkey/eclipse-override.test.ts"
  - "apps/web/src/lib/core/hotkey/getCommands.ts"
  - "apps/web/src/lib/core/hotkey/hotkeys.ts"
  - "apps/web/src/lib/core/hotkey/scope-activation.test.ts"
  - "apps/web/src/lib/core/hotkey/state.ts"
  - "apps/web/src/lib/core/hotkey/tokens.ts"
  - "apps/web/src/lib/core/hotkey/types.ts"
  - "apps/web/src/lib/core/hotkey/utils.ts"
severity: user-facing
source: enriched
---

# fix(hotkeys): fix hotkey scope issues

[#5843](https://github.com/macro-inc/macro/pull/5843), merged 2026-08-24.

## Symptom

Block shortcuts could stop working when the split header had focus or after interacting with the sidebar.

## Root cause

Blocks registered in a narrower scope than the split header, and sidebar focus could switch the active scope to global. Keyed and unkeyed commands were also stored separately and could get out of sync.

## Fix

Block handlers register at the split scope and unregister when their owner unmounts. `sidebar.tsx` makes sidebar focus scope-neutral, and `apps/web/src/lib/core/hotkey/hotkeys.ts` uses a single command array per scope.

## How it was found

_not recorded_

## Prevention

`apps/web/src/lib/core/hotkey/eclipse-override.test.ts` and `scope-activation.test.ts` add coverage for hotkey overrides and scope activation.

## Prior art

None found.
