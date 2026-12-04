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
source: enriched
---

# fix(search): read type:event and type:meeting as calendar events

[#12821](https://github.com/macro-inc/macro/pull/12821), merged 2026-12-01.

## Symptom

Search treated `type:event` and `type:meeting` as literal terms instead of calendar filters.

## Root cause

The backend `Kinds::named` and frontend `TYPE_NAMES` did not recognize those names, and completion matched only canonical type labels.

## Fix

`search_operators.rs` and `search-operators.ts` recognize event and meeting aliases, including plurals. Operator completions and mobile starter logic use the shared names.

## How it was found

_not recorded_

## Prevention

The shared `typed_operators.json` fixture covers parsing, and `search-operator-completions.test.ts` and `search-starters.test.ts` cover suggestions.

## Prior art

None found.
