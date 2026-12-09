---
pr: 428
title: "fix(web): keep user-name cache signals out of the views that read them"
date: 2026-12-07
area: "web"
crates:
  - "web"
paths:
  - "apps/web/docs/reactivity-and-data-reference.md"
  - "apps/web/src/lib/queries/auth/user-name-cache.test.ts"
  - "apps/web/src/lib/queries/auth/user-name-cache.ts"
  - "postmortems/2026/2026-12-07-pr428-keep-user-name-cache-signals-out-of-the-views-that-read-them.md"
severity: internal
source: written
---

# fix(web): keep user-name cache signals out of the views that read them

[#428](https://github.com/macro-inc/macro-internal/pull/428).

## Symptom

In dev builds, a closed desktop tab's view tree and DOM stayed in memory.
Heap snapshots of closed tabs traced about 850 elements to the user-name
cache's timer and about 1,400 to Chat's teammate-DM filter memo.

## Root cause

`createUserNameCache` made each name's revision signal in `entryFor`, during
whichever reader's computation first asked for that name, and its scope
signals during whichever reader first used the cache. Solid's dev build
records the current owner on every signal (`signal.graph`). The cache keeps
entries in its map (reached from its expiry and batch timers), and other
views' computations keep the signal in their sources: Chat's teammate-DM
filter reads agent and deactivation status through the same cache. Either
path reached the first reader's computation, its owner, and the closed
view. The runtime's `untrack` around creation cleared the listener but not
the owner.

## Fix

The cache makes its signals under a detached root of their own
(`createRoot(..., null)`), so no reader's owner is recorded on them.
Production builds record no owner on signals, so they were not affected.

## How it was found

Heap-snapshot retainer classification of closed desktop tabs, while
freeing closed tabs' views (macro-inc/macro#13940).

## Prevention

Two GC tests in `user-name-cache.test.ts` force a collection after a
reader is disposed and expect its computation to be gone: one reader
shares its name with a live reader (and another's name goes idle), the
other created the cache. Each fails without its half of the fix. The
FE-59 reference notes that long-lived caches make their signals under no
view's owner.

## Prior art

All in the earlier repository (macro-inc/macro):

- #13940: closed views' owners are disposed; cross-view edges and the dev
  owner graph keep them reachable. It listed this cache as a follow-up.
- #12183: reactive primitives made without their intended owner kept
  closed views reachable; long-lived work moved to module scope.
- #10405: per-slot state lives under an owner the layout controls
  (`createOwnedSlots`), so it dies with the view.
- #6889: long-lived query callbacks that close over view owners retain
  detached DOM (FE-69).
