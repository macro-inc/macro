---
pr: 13225
title: "fix(search): stop the Search field crashing the page as it is torn down"
date: 2026-12-03
area: "search"
crates:
  - "web"
paths:
  - ".agents/rules/web/solid.md"
  - "apps/web/src/features/next-soup/soup-view/filters-bar/search-operator-highlight.test.ts"
  - "apps/web/src/features/next-soup/soup-view/filters-bar/search-operator-highlight.ts"
severity: user-facing
source: backfilled
---

# fix(search): stop the Search field crashing the page as it is torn down

[#13225](https://github.com/macro-inc/macro/pull/13225), merged 2026-12-03.

## Symptom

_not recorded_

## Root cause

The Search page could replace itself with the app's error screen, "Something went terribly wrong: e[t] is not a function". Error tracking recorded it 20 times on dev on 2026-12-02, all on `/app/search`, and none in production. In production, typed search (`enable-search-operators`) is on only for the experimental-features cohort.

It happens in a Search tab that has been open a while, when its local GraphQL cache changes hands:

1. The cache fails closed, or a tab on a newer build takes it over.
2. The app falls back to the network.
3. The routes remount, which disposes the Search field.

On dev this happens after deploys, so one tab hit it every one to two minutes. The error is thrown while the field is torn down. The source-mapped stack ends in the cleanup of the operator highlight plugin, at its Lexical root listener's unregister.

## Fix

Lexical calls a root listener one last time as it unregisters it. The highlight's listener redraws, and since #12755 a redraw reads the field's known names: a memo derived from operator lookups that the remounting view also reads. When the view re-runs, Solid disposes its children before those memos, so the field's cleanup runs while the names are still out of date. Reading them recomputes them, and Solid first re-runs the out-of-date owner, which is the view in the middle of disposing the field. The field is disposed a second time, and the nested call empties the list Lexical's `mergeRegister` is still iterating:

```
view re-runs → cleanNode(view) → field cleanup → unregisterRoot()   [mergeRegister loop]
                                    └─ listener(null) → draw() → knownNames()   (pending memo)
                                         └─ Solid re-runs view → cleanNode(view) again
                                              └─ field cleanup → unregisterRoot() finishes, empties the list
                                 ← back in the first loop: func[0]() → "func[i] is not a function"
```

Seen live on dev's own build: a Search tab with logpoints on the highlight's cleanup was open when a newer build took over its cache. The cleanup was entered three times, nested. Each nested entry was reached from the one before it through `draw` → `props.knownNames` → Solid `readSignal` → `runUpdates` → `lookUpstream` → `runTop` → `updateComputation` → `cleanNode` → `pluginManager.cleanup`, and then the tab logged `e[t] is not a function`.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/next-soup/soup-view/filters-bar/search-operator-highlight.test.ts`

## Prior art

_not recorded_
