---
pr: 13940
title: "fix(webapp): free closed desktop tabs' views"
date: 2026-12-04
area: "webapp"
crates:
  - "web"
paths:
  - "apps/web/patches"
  - "apps/web/src/components/app/tab-layout/browser-test/closed-tab-memory.browser.e2e.ts"
  - "apps/web/src/components/app/tab-layout/browser-test/fixture.tsx"
  - "apps/web/src/lib/queries/solid-query-cache-listeners.test.ts"
  - "apps/web/src/lib/urql-solid/query-observer.test.ts"
  - "apps/web/src/lib/urql-solid/query-observer.ts"
  - "nix-support/node_modules-hashes.json"
severity: user-facing
source: written
---

# fix(webapp): free closed desktop tabs' views

[#13940](https://github.com/macro-inc/macro/pull/13940), merged 2026-12-04.

## Symptom

Closing desktop tabs left most of the closed tabs' DOM and listeners in memory, so the desktop app's memory grew with every tab opened during a session.

## Root cause

Every closed view's owner was disposed. A mutation or query cache notifies its listeners synchronously, inside whichever computation changed it, which is most often a live view's `useMutation` computed calling `observer.setOptions(options())`. solid-query's `useMutationState`, `useIsMutating` and `useIsFetching` listeners read their memos without `untrack`, so that live computation listed every mounted view's memos as its sources. Once those views closed, their disposed memos stayed in the live computation's `sources`, and each memo's owner reached its view's tree and DOM.

`useQueries` had the same edge from the other side: it called `setQueries` and subscribed its observer tracked, and both notify the query cache synchronously.

Separately, urql can deliver a first result synchronously inside `subscribe`. A listener that threw there skipped `QueryObserver` storing its subscription, so `destroy()` never tore the operation down and the client kept the sink.

## Fix

The bun patch to `@tanstack/solid-query` 5.90.3 runs those three listeners untracked, and so do the calls that notify the caches from inside a hook's computation: `useMutation`'s `setOptions`, and `useQueries`' `setQueries` and observer subscription. TanStack/query#11359 fixes part of this upstream. `QueryObserver.execute` holds a listener error thrown during `subscribe` until the subscription exists, then takes its existing error path, which unsubscribes; an End that arrives inside `subscribe` after that error no longer completes the execution.

## How it was found

Heap snapshots of the desktop app's web build, after closing six tabs: the retainer paths of tagged closed-tab elements led through a live `useMutation` computed's `sources` to a disposed `useMutationState` memo.

## Prevention

- `solid-query-cache-listeners.test.ts` pairs each patched hook with an unpatched writer or listener, so removing any one hook's `untrack` fails exactly one case: a live view re-runs on another view's filter change and keeps a disposed reader's memos as sources.
- The tab-layout browser suite's `closed-tab-memory.browser.e2e.ts` forces a GC after closing tabs and expects no detached documents.
- `query-observer.test.ts` fails when the operation outlives a throwing listener, and when a source that ends inside `subscribe` resolves a refetch the listener failed.

## Prior art

- [#12183](https://github.com/macro-inc/macro/pull/12183) postmortems/2026/2026-11-25-pr12183-record-item-opens-without-a-mutation-hook.md: an ownerless mutation hook's cache subscription joined mounted views' reactive graphs and was never disposed. Same family: cross-view reactive edges through the mutation cache.
- [#12464](https://github.com/macro-inc/macro/pull/12464) postmortems/2026/2026-11-30-pr12464-stop-create-menus-from-leaking-unowned-solid.md: memos created outside an owner outlived their view.
- [#6889](https://github.com/macro-inc/macro/pull/6889) postmortems/2026/2026-10-08-pr6889-query-memory-leaks.md: cached query callbacks kept detached views through their closures (FE-69). That pattern still holds closed tabs until `gcTime` and is left as a follow-up.

Pattern: TanStack caches outlive views and reach them through reactive edges or closures, so anything a cache holds or calls must not read a view's reactive state tracked.
