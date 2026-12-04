---
pr: 1420
title: "fix(soup): performance regression when selecting in preview mode"
date: 2026-02-09
area: "soup"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/create-soup-state.ts"
severity: user-facing
source: enriched
---

# fix(soup): performance regression when selecting in preview mode

[#1420](https://github.com/macro-inc/macro/pull/1420), merged 2026-02-09.

## Symptom

Selection in the Soup preview became slower.

## Root cause

`peekOffset` called `navigateBy` and then restored focus, notifying focus readers twice just to look up a position.

## Fix

Extract `calculateFocusItem` in `create-soup-state.ts` and use it from `peek` without writing focus. Keep the signal write in `setFocus` for actual navigation.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
