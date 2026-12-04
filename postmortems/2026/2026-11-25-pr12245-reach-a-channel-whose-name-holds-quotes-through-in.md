---
pr: 12245
title: "fix(search): reach a channel whose name holds quotes through in:#"
date: 2026-11-25
area: "search"
crates:
  - "docs"
  - "search_service"
  - "web"
paths:
  - "apps/docs/product/search.mdx"
  - "apps/web/src/features/next-soup/core/search-operator-completions.test.ts"
  - "apps/web/src/features/next-soup/core/search-operator-completions.ts"
  - "apps/web/src/features/next-soup/soup-view/search-operator-lookup.test.ts"
  - "apps/web/src/features/next-soup/soup-view/search-operator-lookup.ts"
  - "crates/search_service/AGENTS.md"
  - "crates/search_service/fixtures/operator_names.sql"
  - "crates/search_service/src/domain/operator_names.rs"
  - "crates/search_service/src/outbound/operator_names.rs"
  - "crates/search_service/src/outbound/operator_names/test.rs"
  - "docs/agent-guide/search.md"
severity: user-facing
source: backfilled
---

# fix(search): reach a channel whose name holds quotes through in:#

[#12245](https://github.com/macro-inc/macro/pull/12245), merged 2026-11-25.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

_not recorded_

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/next-soup/core/search-operator-completions.test.ts`
- `apps/web/src/features/next-soup/soup-view/search-operator-lookup.test.ts`

## Prior art

_not recorded_
