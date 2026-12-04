---
pr: 996
title: "fix(ui): fix class reactivity and add new `cn` utility for classes"
date: 2026-01-14
area: "ui"
crates: []
paths:
  - "js/app/bun.lock"
  - "js/app/package.json"
  - "js/app/packages/ui/components/Button.tsx"
  - "js/app/packages/ui/utils/classname.ts"
severity: user-facing
source: backfilled
---

# fix(ui): fix class reactivity and add new `cn` utility for classes

[#996](https://github.com/macro-inc/macro/pull/996), merged 2026-01-14.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

This PR adds `clsx` as a dependency (although we probably could just inline it since it's small) and introduces a new `cn` utility for writing complicated classes and then piping them through `twMerge` to be merged. 

Also: 
- Fixes an issue where the `Button` component's class property was not reactive
- Removes `classList` use from `Button` in favor of using the `cn` utility. This also removes the need for using `!` (important) after certain classes

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
