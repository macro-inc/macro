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
source: enriched
---

# fix: create commands

[#317](https://github.com/macro-inc/macro/pull/317), merged 2025-11-24.

## Symptom

Create commands were missing from the Help Drawer and Command Menu. Holding a creation shortcut could create multiple documents.

## Root cause

Creation commands were tied to the Launcher registration. The keyboard path permitted held shortcuts to trigger creation repeatedly.

## Fix

Move creatable block definitions into `CREATABLE_BLOCKS` in `Launcher.tsx` and register their shortcuts under the Create scope in `GlobalHotkeys.tsx`. Update Launcher keyboard handling to prevent repeated creation from holding a shortcut, and add Projects to the Launcher.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
