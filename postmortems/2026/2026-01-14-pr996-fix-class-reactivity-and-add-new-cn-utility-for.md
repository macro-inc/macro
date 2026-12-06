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
source: enriched
---

# fix(ui): fix class reactivity and add new `cn` utility for classes

[#996](https://github.com/macro-inc/macro/pull/996), merged 2026-01-14.

## Symptom

A button's styling did not update when its `class` prop changed.

## Root cause

`Button.tsx` computed the merged class string during component initialization, outside the reactive JSX expression.

## Fix

`Button.tsx` merges its classes at the point of use with `cn`, which composes conditional classes with `clsx` before passing them to `twMerge`. The button uses this path for its conditional styling as well.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
