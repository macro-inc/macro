---
pr: 9040
title: "fix(routines): switch to Run History when its tab is clicked"
date: 2026-10-28
area: "routines"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/split-layout/components/SplitHeaderContextMenu.tsx"
severity: user-facing
source: backfilled
---

# fix(routines): switch to Run History when its tab is clicked

[#9040](https://github.com/macro-inc/macro/pull/9040), merged 2026-10-28.

## Symptom

_not recorded_

## Root cause

Clicking **Run History** on a routine did nothing: the tab never selected, and arrow keys couldn't reach it either. MACRO-3965.

Kobalte's `ContextMenu` provides its item collection around its trigger as well as its content. The split header menu (`SplitHeaderContextMenu`) wraps every view top bar in that trigger. The routine view's `TabSelector.Root` sits outside the top bar so it can own both panels, so its tab triggers registered with the menu's collection instead of their own Tabs root. Tabs then found no items, treated Run History as disabled (pointerdown ignored, mousedown default-prevented), and kept Overview selected.

Unit tests passed because they render the editor without split context, where `SplitHeaderContextMenu` returns its children unwrapped.

## Fix

```
Tabs.Root (collection A)
└─ ViewShell.TopBar
   └─ ContextMenu (collection B)          before: triggers join B
      └─ ContextMenu.Trigger
         └─ DomCollectionContext = A      after: triggers join A again
            └─ Tabs.List → Tabs.Trigger
```

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
