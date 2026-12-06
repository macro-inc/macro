---
pr: 1569
title: "fix: make focus first entity reactive"
date: 2026-02-18
area: "repo"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/soup-view/soup-view.tsx"
severity: user-facing
source: enriched
---

# fix: make focus first entity reactive

[#1569](https://github.com/macro-inc/macro/pull/1569), merged 2026-02-18.

## Symptom

_not recorded_

## Root cause

`SoupViewList` created the focus effects inside `registerFocusEffects`, with the initial focus decision captured as a plain argument.

## Fix

`soup-view.tsx` declares the effects at component scope and gates them with `focusEffectsEnabled` and `moveInitialFocus`. `registerFocusEffects` now sets the signals that govern focus behavior.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
