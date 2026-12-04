---
pr: 317
title: "fix: create commands"
date: 2025-11-24
area: "repo"
crates: []
paths:
  - "js/app/packages/app/component/GlobalHotkeys.tsx"
  - "js/app/packages/app/component/Launcher.tsx"
  - "js/app/packages/block-project/component/ProjectCreateMenu.tsx"
  - "js/app/packages/core/hotkey/hotkeys.ts"
  - "js/app/packages/core/hotkey/tokens.ts"
  - "js/app/packages/service-storage/projects.ts"
severity: user-facing
source: backfilled
---

# fix: create commands

[#317](https://github.com/macro-inc/macro/pull/317), merged 2025-11-24.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Create commands were no longer showing up correctly in the Help Drawer or in the Command Menu. Refactored Launcher so that we get this.

Additionally, added Projects to Launcher, and fixed the bug where you would create multiple docs by holding down the hotkey.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
