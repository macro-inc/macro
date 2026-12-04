---
pr: 3849
title: "fix(soup): restore collapse animation on inbox swipe mark done"
date: 2026-06-12
area: "soup"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/create-soup-state.ts"
severity: user-facing
source: enriched
---

# fix(soup): restore collapse animation on inbox swipe mark done

[#3849](https://github.com/macro-inc/macro/pull/3849), merged 2026-06-12.

## Symptom

Swiping an inbox row to mark it done made it vanish without its collapse animation.

## Root cause

In `create-soup-state.ts`, the collapse condition checked only `not-done`. Inbox tabs use the `inbox` or `noise` focus predicate, so removal skipped the animation.

## Fix

`createSoupState` checks `COLLAPSE_ON_DONE_PREDICATES` for any active predicate that excludes done items. The swipe can then wait for the row to collapse before optimistic removal.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
