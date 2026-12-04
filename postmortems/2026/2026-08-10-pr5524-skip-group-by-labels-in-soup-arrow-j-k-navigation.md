---
pr: 5524
title: "fix: skip group-by labels in soup arrow/j/k navigation"
date: 2026-08-10
area: "repo"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/split-layout/components/SplitHeader.tsx"
  - "apps/web/src/features/next-soup/create-soup-state.test.ts"
  - "apps/web/src/features/next-soup/soup-view/use-soup-navigation-hotkeys.test.ts"
  - "apps/web/src/features/next-soup/soup-view/use-soup-navigation-hotkeys.ts"
severity: user-facing
source: enriched
---

# fix: skip group-by labels in soup arrow/j/k navigation

[#5524](https://github.com/macro-inc/macro/pull/5524), merged 2026-08-10.

## Symptom

In grouped views, arrow keys and J/K stopped at headers. Shift selection could get stuck there.

## Root cause

The keyboard handlers and preview header buttons called list navigation without passing `skipGroupHeaders`.

## Fix

Pass `skipGroupHeaders: true` in `use-soup-navigation-hotkeys.ts` and the preview buttons in `SplitHeader.tsx`. Direct header actions still support focusing and toggling a group.

## How it was found

_not recorded_

## Prevention

`create-soup-state.test.ts` exercises the skip option, and `soup-view/use-soup-navigation-hotkeys.test.ts` covers J/K, arrows, and Shift+J.

## Prior art

None found.
