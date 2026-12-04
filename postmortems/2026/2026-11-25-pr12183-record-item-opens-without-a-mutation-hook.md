---
pr: 12183
title: "fix(web): record item opens without a mutation hook"
date: 2026-11-25
area: "web"
crates:
  - "web"
paths:
  - ".agents/rules/web/solid.md"
  - "apps/web/src/lib/core/internal/BlockLoader.test.tsx"
  - "apps/web/src/lib/core/internal/track-open-ownership.test.ts"
  - "apps/web/src/lib/core/internal/track-open.test.ts"
  - "apps/web/src/lib/core/internal/track-open.ts"
  - "apps/web/src/lib/core/internal/trackBlockOpened.test.ts"
  - "apps/web/src/lib/core/internal/trackBlockOpened.ts"
  - "apps/web/src/lib/queries/history/history.ts"
  - "apps/web/src/lib/queries/history/tests/cached-view.test.tsx"
severity: user-facing
source: backfilled
---

# fix(web): record item opens without a mutation hook

[#12183](https://github.com/macro-inc/macro/pull/12183), merged 2026-11-25.

## Symptom

_not recorded_

## Root cause

Opening an item records it in the user's history (Recents, Quick Access, viewed time). `trackOpen` awaits a lazy import before recording, so it called the `useUpsertToHistoryMutation` hook with no Solid owner. Each open left the hook's memo and computeds, and its mutation-cache subscription, undisposed:

- Setting the mutation's options notifies the mutation cache synchronously, and every mounted `useMutationState` (soup views, pending appearance, property options) rereads its signals inside that leaked computation. The computation then sits in a live view's observers and holds, through its sources, views that have since closed, with their owner trees and DOM.
- The hook's observer never unsubscribed, so every recorded open also stayed in the mutation cache for the session.

The web, desktop and mobile apps all run this code; desktop sessions stay open longest.

Task: https://macro.com/app/task/01a20fd1-06c6-7619-917a-301ab3eec720

## Fix

- `queries/history`: the history upsert's options are module-scope. `recordHistoryView` builds and executes the mutation from them without a hook or observer: the same client, `onMutate` cancel, `onError` restore, `onSettled` invalidation and cached-history stamp as the hook, failures still dropped, and the settled mutation leaves the cache after its gcTime.
- `trackBlockOpened`'s `track` records through it and no longer takes a query client.
- `track-open-ownership.test.ts` records every Solid owner `trackOpen` creates. On the old code it finds three computations with no owner and the mutation never leaves the cache; both now pass.
- FE-59 in `.agents/rules/web/solid.md` now covers hooks called after an `await` and names this pattern.

No user-visible change. Ships over the air (web only); no native release needed.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/core/internal/BlockLoader.test.tsx`
- `apps/web/src/lib/core/internal/track-open-ownership.test.ts`
- `apps/web/src/lib/core/internal/track-open.test.ts`
- `apps/web/src/lib/core/internal/trackBlockOpened.test.ts`
- `apps/web/src/lib/queries/history/tests/cached-view.test.tsx`

## Prior art

_not recorded_
