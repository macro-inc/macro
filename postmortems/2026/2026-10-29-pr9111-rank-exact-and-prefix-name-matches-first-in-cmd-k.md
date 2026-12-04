---
pr: 9111
title: "fix(command): rank exact and prefix name matches first in Cmd+K"
date: 2026-10-29
area: "command"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/command/rank-command-search-items.test.ts"
  - "apps/web/src/features/command/rank-command-search-items.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/menu/MentionsMenu/utils/mention-ranking.ts"
  - "apps/web/src/lib/core/util/freshSort.test.ts"
  - "apps/web/src/lib/core/util/freshSort.ts"
  - "docs/agent-guide/navigation.md"
severity: user-facing
source: backfilled
---

# fix(command): rank exact and prefix name matches first in Cmd+K

[#9111](https://github.com/macro-inc/macro/pull/9111), merged 2026-10-29.

## Symptom

_not recorded_

## Root cause

Typing a project's full name into Cmd+K could leave that project near the
bottom of the results, under recently viewed documents and tasks that merely
contained the same words. Cmd+K scored every fuzzy match the same
(`gapPenaltyWeight` and `startBonusDecay` defaulted to 0, so each match scored
100), and nothing favored exact or prefix names, so typed results were ordered
by recency alone.

The @ menu had the same problem and fixed it in #9069 with numeric exact and
prefix boosts, but that fix lived only in the mention ranking. As numeric
multipliers they also lose to Cmd+K's 3x channel boost: a channel that only
starts with the query would still outrank an exact-named project.

## Fix

Name relevance lives in `freshSort`, the scorer both menus already use, and is
defined once:

```
NAME_MATCH_RANKING (freshSort)
  rank groups: exact name > name starts with query > other match
  within a group: gap + late-start penalties, measured on the row's label
        │                                │
        ▼                                ▼
MENTION_RANKING_CONFIG.query      rankCommandSearchItems (Cmd+K, mobile name search)
  + recency/brevity weights          + recency weights
  + kind/bucket boosts               + channel 3x, DM 1.8x, people grouping
```

Each result carries a `nameMatchRank` (2 exact, 1 prefix, 0 other), and results
sort by it before the blended score. Each menu keeps its own weights and type
boosts, which order rows within a group but never lift a row past a better name
match.

Search text is the fuzzy haystack, and some rows add more than their label:
people, contacts and companies append emails or domains, and commands put tags
and keywords before the label. `getDisplayName` gives the label, and both the
name group and the match position are measured on it, so those extras neither
hide an exact name nor count as a late start.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/command/rank-command-search-items.test.ts`
- `apps/web/src/lib/core/util/freshSort.test.ts`

## Prior art

_not recorded_
