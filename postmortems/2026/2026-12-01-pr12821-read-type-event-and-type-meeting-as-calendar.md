---
pr: 12821
title: "fix(search): read type:event and type:meeting as calendar events"
date: 2026-12-01
area: "search"
crates:
  - "docs"
  - "search_service"
  - "web"
paths:
  - "apps/docs/product/search.mdx"
  - "apps/web/src/features/command/mobile/search-starters.test.ts"
  - "apps/web/src/features/command/mobile/search-starters.ts"
  - "apps/web/src/features/next-soup/core/search-operator-completions.test.ts"
  - "apps/web/src/features/next-soup/core/search-operator-completions.ts"
  - "apps/web/src/features/next-soup/core/search-operators.ts"
  - "crates/search_service/AGENTS.md"
  - "crates/search_service/src/api/search/search_operators.rs"
  - "crates/search_service/src/api/search/search_operators/typed_operators.json"
  - "docs/agent-guide/search.md"
severity: user-facing
source: backfilled
---

# fix(search): read type:event and type:meeting as calendar events

[#12821](https://github.com/macro-inc/macro/pull/12821), merged 2026-12-01.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

- Both readers now take `event`, `events`, `meeting` and `meetings` for calendar. The fixture has rows for each, for mixed case, for `type:meeting OR type:task`, and for the partial `type:meet`, which stays a word.
- Suggestions now offer each kind by the first of its names that the typed value starts. A row therefore writes the word being typed:
  - `type:mee` offers `type:meeting`;
  - `type:e` offers `type:email` and `type:event`.
- The search bar uses `searchOperatorTypedWhole` to decide whether Enter takes the first row or runs the search. It judges that by comparing the field's last word with each row's text. A name typed whole (`type:meetings`) matches its own hidden row, so Enter runs the search instead of rewriting it to `type:calendar`.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/command/mobile/search-starters.test.ts`
- `apps/web/src/features/next-soup/core/search-operator-completions.test.ts`

## Prior art

_not recorded_
