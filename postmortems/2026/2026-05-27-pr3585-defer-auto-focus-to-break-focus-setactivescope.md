---
pr: 3585
title: "fix(soup-view): defer auto-focus to break focus/setActiveScope loop"
date: 2026-05-27
area: "soup-view"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/soup-view/soup-view.tsx"
severity: user-facing
source: enriched
---

# fix(soup-view): defer auto-focus to break focus/setActiveScope loop

[#3585](https://github.com/macro-inc/macro/pull/3585), merged 2026-05-27.

## Symptom

Soup autofocus could trigger a stack overflow with the sidebar context menu still mounted.

## Root cause

The focus effect in `soup-view.tsx` called DOM `focus()` synchronously. The hotkey focus handler read and wrote `activeScope` inside the effect's tracking scope, causing the effect to invalidate itself.

## Fix

The effect captures the element and calls `focus()` in a microtask. The hotkey handler then runs outside the effect's tracking scope.

## How it was found

The PR body records that the overflow surfaced through the mounted context menu's disabled-state getters.

## Prevention

No new regression test added.

## Prior art

None found.
