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
source: enriched
---

# fix(search): reach a channel whose name holds quotes through in:#

[#12245](https://github.com/macro-inc/macro/pull/12245), merged 2026-11-25.

## Symptom

The channel search operator could not match channel names containing literal double quotes.

## Root cause

The search parser removed quote delimiters, while `channels_named` compared the result with names that still contained literal quotes.

## Fix

Compare channel names without literal quotes in `operator_names.rs` and normalize completion values in the web lookup. The user can search by the channel's unquoted name.

## How it was found

_not recorded_

## Prevention

Added backend matching and frontend completion coverage in `operator_names/test.rs` and `search-operator-completions.test.ts`.

## Prior art

- [#12229](https://github.com/macro-inc/macro/pull/12229): Applied equivalent quote normalization to tag operators.
