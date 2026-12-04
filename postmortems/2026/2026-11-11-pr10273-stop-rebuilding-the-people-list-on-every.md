---
pr: 10273
title: "fix(quick-access): stop rebuilding the people list on every keystroke and page"
date: 2026-11-11
area: "quick-access"
crates:
  - "web"
paths:
  - "apps/web/src/lib/core/context/quickAccess/person-list.provider.test.tsx"
  - "apps/web/src/lib/core/context/quickAccess/person-list.ts"
severity: user-facing
source: backfilled
---

# fix(quick-access): stop rebuilding the people list on every keystroke and page

[#10273](https://github.com/macro-inc/macro/pull/10273), merged 2026-11-11.

## Symptom

_not recorded_

## Root cause

The Quick Access person window reads the search term and its own query state (cursor and generation) while it is being set up. Quick Access builds each list inside a memo, so that memo subscribed to those values and rebuilt the entire list whenever they changed:

- every keystroke in the command menu tore the list down and built a new one;
- requesting the next page of people set the cursor, which rebuilt the list back at page one, still reporting more pages. The command menu pages automatically near the end of its results, so it asked again immediately, without end. Each cycle repeated the cache search and the people search.

A typed search matching more than one page of people could therefore freeze the tab and starve the cache worker shared by the other tabs. No error was thrown, so nothing was reported. The same path serves mobile name search and the people property pickers.

## Fix

- Set up the person window untracked in `createPersonList`, so a list is built once and its window re-queries and pages in place.
- Add a regression test that mounts the real provider and person list, types, and pages automatically. Before the fix the list is built again on each keystroke and never leaves the first page; now it is built once and reaches the second page with one request.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/core/context/quickAccess/person-list.provider.test.tsx`

## Prior art

_not recorded_
