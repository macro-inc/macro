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
source: backfilled
---

# fix(hotkeys): fix hotkey scope issues

[#5843](https://github.com/macro-inc/macro/pull/5843), merged 2026-08-24.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

We were running into issues where block-scoped hotkeys were not activating because the split header was focused. We now register block hotkeys to the split scope, and automatically dispose of them when the register callsite is unmounted. Additionally we fix a class of issues where the `global` scope would become active after interacting with the sidebar. 

We also unify the keyed and unkeyed hotkey command storage. Previously keyed commands were kept in a map indexed by hotkey, and unkeyed commands were stored separately. This led to bugs where one would be updated but not the other. We now use a single array of Commands per scope. This will make hotkey lookups slower. This should be fine given the scale of hotkeys in our app, but if we notice any performance degradation we can introduce a derived per-key index, rebuilt on mutations.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/core/hotkey/eclipse-override.test.ts`
- `apps/web/src/lib/core/hotkey/scope-activation.test.ts`

## Prior art

_not recorded_
