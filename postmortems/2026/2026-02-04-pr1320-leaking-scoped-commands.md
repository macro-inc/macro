---
pr: 1320
title: "fix(hotkeys): leaking scoped commands"
date: 2026-02-04
area: "hotkeys"
crates: []
paths:
  - "js/app/packages/core/hotkey/hotkeys.ts"
  - "js/app/packages/core/hotkey/utils.test.ts"
  - "js/app/packages/core/hotkey/utils.ts"
severity: user-facing
source: enriched
---

# fix(hotkeys): leaking scoped commands

[#1320](https://github.com/macro-inc/macro/pull/1320), merged 2026-02-04.

## Symptom

Hotkey commands accumulated as their scopes were destroyed, retaining detached DOM nodes and the data they referenced.

## Root cause

`removeScope` in `core/hotkey/utils.ts` did not remove the scope's commands from the global token map. Those entries kept the command closures alive.

## Fix

`removeScope` removes its commands from the global map and clears its own command collections. The new `removeCommandsFromTokenMap` helper filters by command identity and is also used by individual hotkey cleanup.

## How it was found

_not recorded_

## Prevention

`js/app/packages/core/hotkey/utils.test.ts` covers single and multiple removals, empty token entries, commands without tokens, and preserving the original map on a no-op.

## Prior art

None found.
