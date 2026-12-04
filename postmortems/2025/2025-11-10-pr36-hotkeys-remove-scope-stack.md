---
pr: 36
title: "fix[hotkeys]: remove scope stack"
date: 2025-11-10
area: "unknown"
crates: []
paths:
  - "js/app/packages/app/component/command/useCommandItems.ts"
  - "js/app/packages/app/component/dock/Dock.tsx"
  - "js/app/packages/core/hotkey/getCommands.ts"
  - "js/app/packages/core/hotkey/hotkeys.ts"
  - "js/app/packages/core/hotkey/state.ts"
  - "js/app/packages/core/hotkey/utils.ts"
severity: user-facing
source: enriched
---

# fix[hotkeys]: remove scope stack

[#36](https://github.com/macro-inc/macro/pull/36), merged 2025-11-10.

## Symptom

_not recorded_

## Root cause

`pushActiveScope` in `hotkey/utils.ts` appended a new entry on each scope change, while hotkey handling only consulted the last entry.

## Fix

Replace `activeScopeStack` in `hotkey/state.ts` with a single `activeScope` initialized to `global`. Scope activation and removal now update that value directly, and command lookup and the dock read it from the same signal.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
