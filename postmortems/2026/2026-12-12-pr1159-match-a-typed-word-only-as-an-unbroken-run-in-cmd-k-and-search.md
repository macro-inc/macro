---
pr: 1159
title: "fix(search): match a typed word only as an unbroken run in Cmd+K and Search"
date: 2026-12-12
area: "search"
crates:
  - "subsequence_match"
  - "cache-core"
  - "cache-turso"
  - "apps/web"
paths:
  - "apps/docs/product/search.mdx"
  - "apps/web/src/features/command/queries/entity-search.ts"
  - "apps/web/src/features/command/queries/service-search.ts"
  - "apps/web/src/features/command/rank-command-search-items.test.ts"
  - "apps/web/src/features/command/rank-command-search-items.ts"
  - "apps/web/src/features/next-soup/soup-view/create-search-state.ts"
  - "apps/web/src/features/soup/search/create-search-state.test.ts"
  - "apps/web/src/features/soup/search/create-search-state.ts"
  - "apps/web/src/features/soup/search/utils.ts"
  - "apps/web/src/lib/core/context/quickAccess/QuickAccessSource.test.ts"
  - "apps/web/src/lib/core/context/quickAccess/QuickAccessSource.tsx"
  - "apps/web/src/lib/core/context/quickAccess/entity-search.test.ts"
  - "apps/web/src/lib/core/context/quickAccess/entity-search.ts"
  - "apps/web/src/lib/core/context/quickAccess/projected-list.ts"
  - "apps/web/src/lib/core/context/quickAccess/types.ts"
  - "apps/web/src/lib/core/util/freshSort.ts"
  - "apps/web/src/lib/core/util/name-match-score.ts"
  - "apps/web/src/lib/core/util/string.test.ts"
  - "apps/web/src/lib/core/util/string.ts"
  - "apps/web/src/lib/graphql-cache/protocol.ts"
  - "apps/web/tauri/graphql_cache_plugin/src/engine/test.rs"
  - "crates/local_cache/cache_core/src/engine.rs"
  - "crates/local_cache/cache_core/src/search.rs"
  - "crates/local_cache/cache_core/src/search/ranking.rs"
  - "crates/local_cache/cache_core/src/search/ranking/test.rs"
  - "crates/local_cache/cache_core/src/search/test.rs"
  - "crates/local_cache/cache_core/tests/initiative.rs"
  - "crates/local_cache/cache_core/tests/search.rs"
  - "crates/local_cache/cache_core/tests/search_buckets.rs"
  - "crates/local_cache/cache_turso/src/storage/search.rs"
  - "crates/local_cache/cache_turso/src/storage/test/search_prefilter.rs"
  - "crates/local_cache/cache_turso/src/storage/test/search_projection.rs"
  - "crates/local_cache/cache_turso/tests/common/contacts.rs"
  - "crates/local_cache/cache_turso/tests/common/search.rs"
  - "crates/local_cache/cache_turso/tests/permission_retirement.rs"
  - "crates/local_cache/cache_turso/tests/search.rs"
  - "crates/local_cache/cache_turso/tests/shared_conformance.rs"
  - "crates/local_cache/cache_turso/tests/web.rs"
  - "crates/types/primitives/subsequence_match/src/lib.rs"
  - "crates/types/primitives/subsequence_match/src/run-fixtures.tsv"
  - "crates/types/primitives/subsequence_match/src/test.rs"
  - "docs/agent-guide/navigation.md"
  - "docs/architecture/graphql-cache.md"
  - "postmortems/2026/2026-12-12-pr1159-match-a-typed-word-only-as-an-unbroken-run-in-cmd-k-and-search.md"
severity: user-facing
source: written
---

# fix(search): match a typed word only as an unbroken run in Cmd+K and Search

[#1159](https://github.com/macro-inc/macro-internal/pull/1159).

## Symptom

Cmd+K, phone name search and the Search page's on-device rows listed channels whose names held a typed word's letters only spread across other words. Typing `acme` listed a channel named "Macro Support x campus events", and in a directory of thousands of support channels a short word brought back thousands of such rows.

## Root cause

The device cache's search (`SearchQuery::matches` and its scorer in `cache_core`) accepted any ordered character subsequence of a name, and the browser copied that rule twice: `matchesTokenSubsequences` for pending cache rows, and `nameMatchQuality`'s gapped fallback for the in-memory ranker every one of these surfaces runs. #919 had defined a name match as a word in the name or one run across its words from a word's start, but only for ordering. Rows that matched by scattered letters still passed every filter.

## Fix

`subsequence_match` gains `run_score` and `holds_run`: a word matches where it occurs whole, or where it runs across the following words from the start of a word, separators skipped. Arabic and Hebrew pointing marks are skipped within a run. The browser mirrors them in `holdsTokenRun` / `matchesTokenRuns`, and `createFreshSearch` gains `unbrokenTermsOnly` (`nameMatchQuality`'s `unbrokenRuns`).

Strictness is a per-call option, not a new default. The cache's search request takes a `tokenMatch` (`TokenMatch::Subsequence` unless a caller asks for `UnbrokenRun`), which its scorer and storage prefilter follow. A Quick Access list takes `unbrokenTermsOnly` and passes it to its local ranking, its pending-row filter and its cache request alike, so its rows never flicker between them; `createSoupFreshSearch` and the shared Soup search state take it too. Only the surfaces in the report ask: Cmd+K (its list, ranking, service rows and CRM contact rows, which the phone's search shares) and the Search page's local pool. Mention and entity pickers, the skills menu, Drive's document search and every other list keep matching a word's letters in order.

## How it was found

A report that a channel couldn't be found by a word its member's name holds. Scoping it found that thousands of unrelated rows matched the same short words by scattered letters.

## Prevention

`run-fixtures.tsv` gives each row's result in both modes and is read by both the Rust (`both_matches_agree_with_the_shared_fixtures`) and browser tests, so the copies of either rule can't drift. Cache, Quick Access, Search state and Cmd+K tests pin the scattered cases (`acme`, `team`, `copper`) as non-matches when strict and as matches by default, and `shared_conformance` pins both modes for both storage backends.

The browser's cache coordinator checks each page request against a list of allowed keys, and a first cut of this change was refused there: every browser Cmd+K search failed in the cache and fell back to the search service, while Quick Access tests, which mock the cache host, passed. A coordinator test now sends a search request built from `Required<SearchCacheArgs>`, so a request field added later doesn't compile there until the coordinator is shown to accept it.

## Prior art

- #919 (list a person named by the query above rows that don't match by name) defined the name-match rule this change now applies as a filter; moving only matcher-rejected rows had changed nothing on dev.
- #11184 (rank people you message above name-matched ones): people search never accepts a gapped subsequence, and its Rust and browser copies stay in step through shared fixtures, the pattern followed here.
- #11095 and #11046: scattered-letter matches were demoted in mention and assignee menus, a narrower fix of the same looseness.
- #9111 (rank exact and prefix name matches first in Cmd+K): name-match tiers decide order first; unchanged.
- #9378 (find conversations by participant names in any order): participant words in any order must keep matching; `outOfOrderChannelMatches` still runs, held to the run rule.
- #11300 (find commands typed in non-Latin scripts in Cmd+K): non-Latin queries; the run rule walks code points and treats any alphabetic or numeric character as a letter.
