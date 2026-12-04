---
pr: 1439
title: "fix(soup): navigation, signal filters, and performance improvements"
date: 2026-02-10
area: "soup"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/filters/signal-filters.ts"
  - "js/app/packages/app/component/next-soup/soup-view/soup-toolbar.tsx"
  - "js/app/packages/app/component/next-soup/soup-view/soup-view-context.tsx"
  - "js/app/packages/app/component/next-soup/soup-view/soup-view.tsx"
  - "js/app/packages/block-project/component/Block.tsx"
severity: user-facing
source: backfilled
---

# fix(soup): navigation, signal filters, and performance improvements

[#1439](https://github.com/macro-inc/macro/pull/1439), merged 2026-02-10.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

- Removes signal filter logic for chats, non task docs, and projects
- Fixes a bug where project soup view hotkeys would override the hotkeys of the soup view where the project was opened from. This was causing the j/k navigation to break
- Improves performance of switching between `Inbox` and `Other`

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
