---
pr: 903
title: "fix(search): find direct messages by name in phone channel search"
date: 2026-12-11
area: "search"
crates:
  - "web"
paths:
  - "apps/docs/product/search.mdx"
  - "apps/web/src/features/command/category-search-filters.ts"
  - "apps/web/src/features/command/mobile/MobileSearchResults.test.tsx"
  - "apps/web/src/features/command/mobile/MobileSearchResults.tsx"
  - "apps/web/src/features/command/queries/entity-search.test.ts"
  - "apps/web/src/features/command/queries/entity-search.ts"
  - "docs/agent-guide/search.md"
severity: user-facing
source: written
---

# fix(search): find direct messages by name in phone channel search

[#903](https://github.com/macro-inc/macro-internal/pull/903).

## Symptom

On a phone, `type:channel` and a person's name listed only `#` channels while
typing, never the direct message with that person, which desktop Search lists.
Full text found it, but only after pressing its button.

## Root cause

Phone name results narrow `type:channel` to the Command K Channels category
(`INDEX_TO_CATEGORY`), which reads only the cache's `channel` bucket. One-to-one
DMs live in the `dm` bucket, which Command K keeps for its DMs category. Group
chats are in `channel` and were already found.

## Fix

A Search view type can list buckets beyond its category
(`searchIndexAlsoLists`): `type:channel` adds `dm`. `useEntitySearch` takes
them as `alsoList`, so the cache search and the search service fallback both
keep DMs. Command K's categories are unchanged.

## How it was found

A dev check of Search on a phone: a DM that desktop's `type:channel` lists by
the person's name was missing from the phone's name results.

## Prevention

A phone `nameSearch` test fails when `type:channel` stops asking for the
`dm` bucket, and an `entitySearchBuckets` test when the extra buckets stop
reaching the search. The wiring between the two (`alsoList` through
`useEntitySearch`) has no unit test; a phone-sized browser check covers it.

## Prior art

- #13090 (`2026-12-02-pr13090-say-why-phone-search-found-nothing-as-the-search.md`):
  phone Search should take operator meaning from desktop Search, not its own copy.
- #842 (`2026-12-11-pr842-list-one-page-of-the-channels-a-name-search-matches.md`):
  desktop `type:channel` treats DMs as channels.
- #6996 (`2026-09-25-pr6996-restore-dm-priority-in-quick-access.md`): Quick Access
  ranks matching DMs high; this change keeps that ranking.
