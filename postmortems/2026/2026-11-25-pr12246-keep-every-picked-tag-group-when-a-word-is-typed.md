---
pr: 12246
title: "fix(search): keep every picked tag group when a word is typed beside them"
date: 2026-11-25
area: "search"
crates:
  - "web"
paths:
  - "apps/web/src/features/next-soup/core/search-operators.test.ts"
  - "apps/web/src/features/next-soup/core/search-operators.ts"
severity: user-facing
source: backfilled
---

# fix(search): keep every picked tag group when a word is typed beside them

[#12246](https://github.com/macro-inc/macro/pull/12246), merged 2026-11-25.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

The search service's request holds one tag group by id, any or all of it (`tag_option_ids`, `tag_filter_mode`). Picked tags written as `tag:A OR tag:B tag:C` and bound by id are two groups, so with a word typed beside them the request carried A or B and dropped C, and items tagged A without C came back, while the feed (no word) applied both. Now, when bound tags form more than one group and one of them holds alternatives (an `OR`, or one token bound to two same-named tags from different tag sets), `searchQueryParts` leaves those tag tokens in the service's text, which reads every tag group by name; two picked tags that must both hold, the usual "Filter by" case, still go by id as one group, and other bound tokens (channels, inboxes) are unchanged.

Accepted edge: in that mix, a bound tag the service can't name (a teammate's personal tag reached through a mention, or a name of ASCII punctuation alone) finds nothing; by name, a picked tag also matches same-named tags in the person's other tag sets.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/next-soup/core/search-operators.test.ts`

## Prior art

_not recorded_
