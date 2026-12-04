---
pr: 11519
title: "fix(search): match one-word prefixes in full in content and names"
date: 2026-11-20
area: "search"
crates:
  - "opensearch_client"
  - "search_service"
paths:
  - "Cargo.lock"
  - "crates/opensearch_client/AGENTS.md"
  - "crates/opensearch_client/Cargo.toml"
  - "crates/opensearch_client/src/search/builder/test.rs"
  - "crates/opensearch_client/src/search/documents/test.rs"
  - "crates/opensearch_client/src/search/query.rs"
  - "crates/opensearch_client/src/search/query/test.rs"
  - "crates/opensearch_client/tests/content_search.rs"
  - "crates/opensearch_client/tests/content_search/fixtures.rs"
  - "crates/opensearch_client/tests/content_search/main.rs"
  - "crates/opensearch_client/tests/content_search/oracle.rs"
  - "crates/search_service/src/api/search/terms.rs"
severity: user-facing
source: enriched
---

# fix(search): match one-word prefixes in full in content and names

[#11519](https://github.com/macro-inc/macro/pull/11519), merged 2026-11-20.

## Symptom

Partial content and name searches could silently omit valid matches for common prefixes.

## Root cause

The phrase-prefix query capped expansions per shard before access filtering. Single-word cases outside the earlier ASCII content path still hit that cap.

## Fix

Use Unicode word boundaries to recognize eligible single-word prefixes in `search/query.rs`. Send the extracted word through the boolean prefix path for both content and names and keep phrase matching for other inputs.

## How it was found

_not recorded_

## Prevention

Add query cases in `crates/opensearch_client/src/search/query/test.rs` and extend the real analyzer and match oracle in `crates/opensearch_client/tests/content_search`.

## Prior art

- [#11475](https://github.com/macro-inc/macro/pull/11475): Applied the uncapped prefix path to single ASCII content terms.
