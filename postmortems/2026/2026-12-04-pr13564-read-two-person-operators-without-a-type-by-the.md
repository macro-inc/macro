---
pr: 13564
title: "fix(search): read two person operators without a type by the kinds each reaches"
date: 2026-12-04
area: "search"
crates:
  - "search_service"
  - "web"
  - "docs"
paths:
  - "apps/docs/product/search.mdx"
  - "apps/web/src/features/command/mobile/MobileSearchResults.test.tsx"
  - "apps/web/src/features/command/mobile/MobileSearchResults.tsx"
  - "apps/web/src/features/next-soup/core/search-operators.test.ts"
  - "apps/web/src/features/next-soup/core/search-operators.ts"
  - "apps/web/src/features/next-soup/core/search-unmatched.test.ts"
  - "apps/web/src/features/next-soup/soup-view/search-empty-reading.ts"
  - "apps/web/src/features/next-soup/soup-view/search-empty-state.tsx"
  - "apps/web/src/features/universal-input/core/search.test.ts"
  - "apps/web/src/features/universal-input/core/search.ts"
  - "apps/web/src/lib/i18n/locales/en/search-results.ts"
  - "crates/search_service/AGENTS.md"
  - "crates/search_service/src/api/search/search_operators.rs"
  - "crates/search_service/src/api/search/search_operators/test.rs"
  - "crates/search_service/src/api/search/search_operators/typed_operators.json"
  - "docs/agent-guide/search.md"
severity: user-facing
source: written
---

# fix(search): read two person operators without a type by the kinds each reaches

[#13564](https://github.com/macro-inc/macro/pull/13564), merged 2026-12-04.

## Symptom

With no `type:`, two different person operators found nothing: `from:me
author:me` marked only `author:me` in the field and listed no results, while
`type:calendar from:me author:me` listed the events.

## Root cause

The reader narrowed the search to tasks for `author:` (and `assignee:`) before
it read `from:`. With tasks alone left, `from:` reached nothing with a sender,
so it became the word "from:me", which nothing holds. The docs say each
operator keeps the results to the kinds it applies to and only a value
nothing can read becomes words.

## Fix

Without a `type:`, `author:` names a task's creator only while every other
operator applies to tasks; beside one that doesn't, it narrows to what it
applies to, so beside `from:` both meet on calendar events as the organizer.
`from:` and `in:` are read when another operator narrowed the search away from
their kinds. The web mirror reads the same way, Search for holds a sender the
reader reads, and operators that share no kind of item say so in the empty
state instead of the generic hint.

## How it was found

A report that two person operators without a type found nothing; reproduced on
dev in the Search view, desktop and phone.

## Prevention

Shared fixture rows in `typed_operators.json`, read by both the service and
web readers, pin the kinds and terms for each pair. Service tests compare the
filters with the `type:calendar` form; web tests cover the field marks, the
empty-state message and Search for.

## Prior art

- [#12578](https://github.com/macro-inc/macro/pull/12578) postmortems/2026/2026-12-01-pr12578-read-from-and-in-for-channels-in-every-search.md: a sender became plain text once filters left out the kind that read it; resolve operators per kind they reach.
- [#13201](https://github.com/macro-inc/macro/pull/13201) postmortems/2026/2026-12-03-pr13201-find-calendar-events-by-organizer-with-from-and.md: `from:` and `author:` name a calendar event's organizer, which this fix relies on to give the pair a kind in common.
- [#13316](https://github.com/macro-inc/macro/pull/13316) postmortems/2026/2026-12-03-pr13316-leave-out-people-named-after-from-author-or.md: minus person operators fell back to words; the minus pair here reads through the same path.

Pattern: an operator left with no kind to apply to falls back to plain text, so a rule that narrows the kinds before reading every operator turns the rest into words.
