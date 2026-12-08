---
pr: 2664
title: "fix: add back cmd+esc to close split"
date: 2026-04-20
area: "repo"
crates: []
paths:
  - "js/app/packages/app/component/settings/Shortcuts.tsx"
  - "js/app/packages/app/component/split-layout/registerSplitHotkeys.ts"
severity: user-facing
source: enriched
---

# fix: add back cmd+esc to close split

[#2664](https://github.com/macro-inc/macro/pull/2664), merged 2026-04-20.

## Symptom

Cmd+Esc no longer closed the active split or went home.

## Root cause

`registerSplitHotkeys.ts` did not bind Cmd+Esc to that action.

## Fix

`registerSplitHotkeys` registers Cmd+Esc alongside Option+Esc. `Shortcuts.tsx` lists Cmd+Esc for the go-home or close-split action.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
