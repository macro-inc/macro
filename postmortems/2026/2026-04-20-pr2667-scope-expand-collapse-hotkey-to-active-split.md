---
pr: 2667
title: "fix: scope expand/collapse hotkey to active split"
date: 2026-04-20
area: "repo"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/soup-view/use-soup-navigation-hotkeys.ts"
severity: user-facing
source: backfilled
---

# fix: scope expand/collapse hotkey to active split

[#2667](https://github.com/macro-inc/macro/pull/2667), merged 2026-04-20.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

- The h/l expand/collapse hotkey in the soup view queried the DOM globally for `[data-entity-id]`, so when multiple splits were open it always matched the first split's toggle button regardless of which split's hotkey fired.
- Scope the lookup to the split that owns the hotkey via `[data-split-id="${splitHandle.id}"]`, then find the entity inside it.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
