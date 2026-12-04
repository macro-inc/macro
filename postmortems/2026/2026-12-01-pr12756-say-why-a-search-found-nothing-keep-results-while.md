---
pr: 12756
title: "fix(search): say why a search found nothing; keep results while loading"
date: 2026-12-01
area: "search"
crates:
  - "docs"
  - "web"
paths:
  - "apps/docs/product/search.mdx"
  - "apps/web/src/features/next-soup/core/search-operator-completions.ts"
  - "apps/web/src/features/next-soup/core/search-operators.ts"
  - "apps/web/src/features/next-soup/core/search-unmatched.test.ts"
  - "apps/web/src/features/next-soup/core/search-unmatched.ts"
  - "apps/web/src/features/next-soup/soup-view/create-search-state.ts"
  - "apps/web/src/features/next-soup/soup-view/empty-states.test.tsx"
  - "apps/web/src/features/next-soup/soup-view/empty-states.tsx"
  - "apps/web/src/features/next-soup/soup-view/filters-bar/soup-view-search-bar.tsx"
  - "apps/web/src/features/next-soup/soup-view/search-empty-state.tsx"
  - "apps/web/src/features/next-soup/soup-view/soup-view-context.tsx"
  - "apps/web/src/features/next-soup/soup-view/soup-view.tsx"
  - "apps/web/src/features/soup/search/create-search-state.test.ts"
  - "apps/web/src/features/soup/search/create-search-state.ts"
  - "apps/web/src/lib/i18n/locales/en/search-results.ts"
  - "docs/agent-guide/search.md"
severity: user-facing
source: backfilled
---

# fix(search): say why a search found nothing; keep results while loading

[#12756](https://github.com/macro-inc/macro/pull/12756), merged 2026-12-01.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

- `createSearchState` (shared by Search, Home, Drive and others) takes a `keepRowsWhileSearching` option, as Mail's data source does. Only the Search view turns it on, and other views keep their exact logic. In the Search view, the service results memo keeps its previous rows while the next query debounces, is pending or is on placeholder data. A query's own rows stay through its refetch, and through a refetch that fails. The memo clears when the service is disabled (empty text).
- `core/search-unmatched.ts` reads the whole query as the search does, with the field's bindings: beside `type:email`, `in:#` names a label, and a bound token names what it stands for. It then maps each group back to its token's position. It finds the first operator whose name the field's lookup can't reach. That lookup is the one the filters use, so "names nothing" agrees with what the search does. The closest known name is:
  - one starting with what was typed;
  - then one containing it, from three letters typed;
  - then one within a quarter of its length in edits, counted by character.

  People come from the recipient source, looked up by the typed name, as the field's suggestions are. The fix is spliced over that token's position. A value on its way to `me` names nothing yet.
- People's names are read through `namedPeopleQueryOptions`, the per-name query the field's lookup already reads for searches with no word, so answers are shared. The lookup's own `useNamedPeople` isn't reused: it asks only for searches with no word, and it answers `[]` both for a name it wasn't asked about and for a failed read. The reader exports `distinctPersonNames`, `MAX_PERSON_NAMES` and `reachesEmail`, so the empty state follows the search's cap and mail rule instead of copying them.
- The view context now exposes the field's operator lookup to the empty state, and a focus hand-off the field provides while mounted. Both are registered the way the lookup already was. `asValue` in the completions is exported as `asSearchValue`, so the fix quotes names exactly as a picked suggestion does.
- The soup view passes `search` to the empty state whenever the trimmed text is non-empty, instead of also requiring the search to have been sent.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/next-soup/core/search-unmatched.test.ts`
- `apps/web/src/features/next-soup/soup-view/empty-states.test.tsx`
- `apps/web/src/features/soup/search/create-search-state.test.ts`

## Prior art

_not recorded_
