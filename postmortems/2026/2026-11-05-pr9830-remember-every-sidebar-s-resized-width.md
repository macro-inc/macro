---
pr: 9830
title: "fix(view-shell): remember every sidebar's resized width"
date: 2026-11-05
area: "view-shell"
crates:
  - "web"
paths:
  - "apps/web/src/components/view-shell/ViewShell.test.tsx"
  - "apps/web/src/components/view-shell/ViewShell.tsx"
  - "apps/web/src/features/channels-view/channels-view-context.tsx"
  - "apps/web/src/features/channels-view/channels-view.test.tsx"
  - "apps/web/src/features/channels-view/channels-view.tsx"
  - "apps/web/src/features/channels-view/constants.ts"
  - "apps/web/src/features/channels-view/persistence.ts"
  - "apps/web/src/features/channels-view/types.ts"
  - "apps/web/src/features/external-view/external-view-skeleton.tsx"
  - "docs/agent-guide/navigation.md"
severity: user-facing
source: backfilled
---

# fix(view-shell): remember every sidebar's resized width

[#9830](https://github.com/macro-inc/macro/pull/9830), merged 2026-11-05.

## Symptom

_not recorded_

## Root cause

Only the Chat sidebar kept a width the user dragged it to. Every other
workspace sidebar (Home, Email, Tasks, Calendar, Drive, Agents, Settings, …)
reset to its default after a reload or a switch to another view, because the
dragged width lived in `ViewShell.Aside`'s local state and was lost on unmount.

## Fix

`ViewShell.Root` already saves sidebar visibility per `asidePreferenceKey`.
It now saves the dragged width beside it, and the saved width replaces the
configured default in the aside layout:

```
drag ends ─▶ Aside.onWidthChangeEnd ─▶ Root.chooseAsideWidth(width)
                                         │
                       macro:pref:view-sidebar:width:<asidePreferenceKey>
                                         │
mount / skeleton ─▶ aside.layout().width = clamp(saved ?? configured)
```

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/components/view-shell/ViewShell.test.tsx`
- `apps/web/src/features/channels-view/channels-view.test.tsx`

## Prior art

_not recorded_
