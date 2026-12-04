---
pr: 12160
title: "fix(search): keep typing in Cmd+K's Search for field in place"
date: 2026-11-25
area: "search"
crates:
  - "web"
paths:
  - "apps/web/src/features/next-soup/soup-view/filters-bar/search/search-facets.tsx"
  - "apps/web/src/features/universal-input/browser-test/global-search.browser.e2e.ts"
  - "apps/web/src/features/universal-input/views/search-draft.tsx"
severity: user-facing
source: backfilled
---

# fix(search): keep typing in Cmd+K's Search for field in place

[#12160](https://github.com/macro-inc/macro/pull/12160), merged 2026-11-25.

## Symptom

_not recorded_

## Root cause

In Cmd+K, when the universal input turns the text into a search whose sender it can't match to one person ("Choose a specific person or channel for …"), the **Search for** field can't be typed into. After the first character, each key lands at the start of the field: `type:` reads `:epyt`. It happens in production too: a build of the current production release behaves the same.

## Fix

```
key in Search for ─► draft fields change ─► SearchDraft rebuilds its filters
   ─► From chip re-reads its contact lookup for the unmatched name (failed, no data)
   ─► solid-query's data getter reads its resource ─► CommandMenu's Suspense suspends
   ─► composer taken out and put back ─► caret at 0
```

- The From chip resolves its selected senders by id. A name the draft couldn't match stays in the list as typed, so that lookup fails.
- Reading `data` on a query with no data reads the query's resource. Under the `Suspense` that wraps the lazily loaded composer in `CommandMenu`, that read suspends. The `Suspense` then takes the composer's DOM out and puts it back, with the editor inside, and the selection resets to the start of the field.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/universal-input/browser-test/global-search.browser.e2e.ts`

## Prior art

_not recorded_
