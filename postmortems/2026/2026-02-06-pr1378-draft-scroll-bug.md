---
pr: 1378
title: "fix(email): Draft scroll bug"
date: 2026-02-06
area: "email"
crates: []
paths:
  - "js/app/packages/block-email/component/BaseInput.tsx"
  - "js/app/packages/block-email/component/EmailContext.tsx"
severity: user-facing
source: backfilled
---

# fix(email): Draft scroll bug

[#1378](https://github.com/macro-inc/macro/pull/1378), merged 2026-02-06.

## Symptom

When composing a reply in the email thread view, the first auto-save of a draft (1 second after typing) causes the scroll position to jump to the bottom. The same issue reproduces when deleting an existing draft after a hard refresh.

## Root cause

`executeSaveDraft()` called `refetchThreadMessages()` after each save, which called `threadQuery.refetch()`. In SolidQuery (`@tanstack/solid-query`), **any query state change** — refetch, invalidation, even `invalidateQueries` with `refetchType: 'none'` — notifies the `QueryObserver`, which triggers `createClientSubscriber` → `Resource.refetch()`. This causes SolidJS `<Suspense>` boundaries to physically detach and reattach DOM nodes (`cleanChildren` / `insertExpression`), resetting `scrollTop` to 0.

The first save is the worst because it adds a new draft message to the thread data (structural change). Subsequent saves update the draft in place, so TanStack Query's structural sharing means no effective data change and no Suspense trigger.

The `startTransition` wrapper inside `createClientSubscriber` does not prevent this — the transition commit still swaps DOM nodes when data structurally changes.

## Fix

**Don't touch the active thread query during draft save at all.** Any interaction with the query (refetch, invalidation, `setQueryData`) triggers the observer → Suspense → scroll reset chain.

Instead:

- **`BaseInput.tsx`**: `refetchThreadMessages()` now records the thread ID in a module-level `Set` via `markThreadDraftSaved()` — zero query interaction.
- **`EmailContext.tsx`**: On `onCleanup` (user navigates away), if the thread had a draft saved, `queryClient.removeQueries()` clears the cached data. The next visit triggers a fresh server fetch that includes the saved draft.

This is safe because:

- During the active session, the draft is visible through `BaseInput`'s own local state — it doesn't need the query cache.
- Other refetch triggers (send message, new email notification, archive) are unaffected and continue to work normally.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
