---
pr: 9378
title: "fix(search): find conversations by participant names in any order"
date: 2026-11-02
area: "search"
crates:
  - "cache-core"
  - "client"
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/command/rank-command-search-items.test.ts"
  - "apps/web/src/features/command/rank-command-search-items.ts"
  - "apps/web/src/lib/core/context/quickAccess/entity-search.test.ts"
  - "apps/web/src/lib/core/context/quickAccess/entity-search.ts"
  - "apps/web/src/lib/core/util/freshSort.test.ts"
  - "apps/web/src/lib/core/util/freshSort.ts"
  - "apps/web/src/lib/core/util/string.ts"
  - "crates/client/cache-core/AGENTS.md"
  - "crates/client/cache-core/src/search.rs"
  - "crates/client/cache-core/src/search/test.rs"
  - "docs/agent-guide/search.md"
severity: user-facing
source: backfilled
---

# fix(search): find conversations by participant names in any order

[#9378](https://github.com/macro-inc/macro/pull/9378), merged 2026-11-02.

## Symptom

_not recorded_

## Root cause

Channel and DM names are generated from participants, but name search depended on the order they were typed. For a conversation named `Avery Morgan, Blair Chen`, `Avery, Blair` ranked it first while `Blair, Avery` left it out of Cmd+K and mobile name results, even though a larger group with the same people still appeared. Two layers caused that:

- The cache search split queries on whitespace only, so `blair,` kept its comma and had to match a comma somewhere after "blair". A larger group has one; the two-person conversation does not.
- uFuzzy, behind the local Quick Access list and the Cmd+K ranker, matches terms in order. Even with the row found, it would only have been appended after the ranked results.

Separately, since Cmd+K grouped exact names first, a DM someone uses all the time under a full name could never pass an unused row whose whole name is the query. Recency only orders rows inside a group, and the full name only starts with the query.

## Fix

```
query "Blair, ave"

cache search     tokens [blair] [ave], each matched on its own, so any order works
Quick Access     uFuzzy in-order matches + channels/DMs holding every term in any order
Chat search      same matching (Soup search), and exact participant sets rank first
Cmd+K ranker     same matching, then name groups:
                   exact          name equals the query
                                  or the query equals the name's first word  (DM, person)
                   participants   the query names every participant          (channels, DMs)
                   prefix         name starts with the query
                   other          everything else
```

A query names every participant when each term starts a word of some participant and every participant has a term of their own. That keeps a larger group below the exact conversation and stops one word from naming two people whose names start with it, while allowing first names, last names, and partial names. Participant sets sit below exact names because `avery morgan` can also name two namesakes, and a DM called exactly that should still win.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/command/rank-command-search-items.test.ts`
- `apps/web/src/lib/core/context/quickAccess/entity-search.test.ts`
- `apps/web/src/lib/core/util/freshSort.test.ts`

## Prior art

_not recorded_
