---
pr: 348
title: "fix(graphql-cache): drop gone list owners when a query key is sent again"
date: 2026-12-09
area: "graphql-cache"
crates:
  - "web"
paths:
  - "apps/web/src/lib/graphql-cache/exchange/network-revalidation-exchange.ts"
  - "postmortems/2026/2026-12-09-pr348-drop-gone-list-owners-when-a-query-key-is-sent-again.md"
severity: user-facing
source: written
---

# fix(graphql-cache): drop gone list owners when a query key is sent again

[#348](https://github.com/macro-inc/macro-internal/pull/348).

## Symptom

On iOS the web view's memory grew by tens of megabytes each time Mail was
opened and never came back, until the system killed the web content process
and the app reloaded.

## Root cause

`networkRevalidationExchange` keeps, per query key, the set of paged lists
(`NetworkRevalidation` owners) that read it. It removed an owner only when the
key tore down, when a send skipped revalidation, or while a mutation refreshed
the queries. A long-lived reader (the Quick Access company feed) keeps one key
alive for the whole session, and every Mail open mounts lists that send the
same key, so each Mail open added an owner that was never removed. An owner's
`revalidate` closure holds its list's query, and through it the list's rows,
its Solid owner graph and the view's detached DOM.

## Fix

When a send adds an owner to a key, the exchange first deletes the key's
owners that report `gone()`. The set now holds only lists that are still
mounted, plus at most those that left since the key was last sent.

## How it was found

Measuring the iOS Simulator's web view across repeated Mail opens: about
37 MB of JS heap survived GC per open. Tracking `Map`/`Set` writes that
outlived the view pointed at the exchange's per-key owner set, which held 95
owners for one key, 94 of them gone. Deleting the gone owners from the running
app freed 1.1 GB of a 2.4 GB heap and 88 of 103 detached Mail panels.

## Prevention

No unit test. What callers see is unchanged: gone owners were already skipped
when a write read the queries again. The leak shows only as retained memory,
and asserting which owners the set still holds, or spying on `gone()`, would
test the exchange's internals rather than its behaviour.

## Prior art

- [macro#8549](https://github.com/macro-inc/macro/pull/8549): persistent callbacks
  retained unmounted views; release on unmount, not at registry teardown.
- [macro#9034](https://github.com/macro-inc/macro/pull/9034): query callbacks built
  in a component capture its scope (FE-69).
- [macro#8533](https://github.com/macro-inc/macro/pull/8533): long-lived registries
  kept obsolete view state; release it once unreachable.
