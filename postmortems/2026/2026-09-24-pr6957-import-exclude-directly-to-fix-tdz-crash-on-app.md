---
pr: 6957
title: "fix(command): import exclude directly to fix TDZ crash on app load"
date: 2026-09-24
area: "command"
crates:
  - "web"
paths:
  - "apps/web/src/features/command/useCommandItems.ts"
severity: user-facing
source: backfilled
---

# fix(command): import exclude directly to fix TDZ crash on app load

[#6957](https://github.com/macro-inc/macro/pull/6957), merged 2026-09-24.

## Symptom

_not recorded_

## Root cause

`useCommandItems.ts` imported `exclude` from the `@core/context/quickAccess` **barrel**. The barrel's side-effect order is `./context` → `./QuickAccessProvider` → `./types`, and `QuickAccessProvider` sits at the head of a long import cycle that leads back to `features/command`:

```
useCommandItems -> quickAccess/index -> QuickAccessProvider -> QuickAccessSource
  -> queries/soup/... -> LexicalMarkdown -> features/entity -> ... -> app-routes
  -> drive-view -> app-sidebar -> features/command/index -> CommandMenu -> useCommandItems
```

So the cycle re-enters `useCommandItems` and runs its module-level initializer

```ts
const QUICK_ACCESS_BUCKETS_BY_CATEGORY = { all: exclude('person'), ... }
```

before the barrel has gotten around to evaluating `./types` — `ALL_BUCKETS` is still in its TDZ, and the whole app fails to boot.

## Fix

Import `exclude` straight from `quickAccess/types`. That module has only type-only imports, so it carries no runtime dependencies and is guaranteed to evaluate before `useCommandItems` — the cycle is out of the path entirely. This is the same remedy Rollup suggests for the reexport-through-barrel warnings the build already prints.

## How it was found

_not recorded_

## Prevention

Production build (`bun run build`) + `bun run preview`, loaded `/app/search` in Chrome: the app boots, `App Version 2.5.0+...` logs, and the only console errors left are the expected 401s from not being logged in against prod services. No `ReferenceError`.

## Prior art

_not recorded_
