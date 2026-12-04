---
pr: 13372
title: "fix(search): leave out each sender joined by OR in a mail search"
date: 2026-12-03
area: "search"
crates:
  - "docs"
  - "search_service"
  - "web"
paths:
  - "apps/docs/product/search.mdx"
  - "apps/web/src/features/next-soup/core/search-operators.test.ts"
  - "apps/web/src/features/next-soup/core/search-operators.ts"
  - "crates/search_service/AGENTS.md"
  - "crates/search_service/src/api/search/search_operators.rs"
  - "crates/search_service/src/api/search/search_operators/test.rs"
  - "crates/search_service/src/api/search/search_operators/typed_operators.json"
  - "crates/search_service/src/api/search/simple/simple_unified/test.rs"
  - "docs/agent-guide/search.md"
severity: user-facing
source: enriched
---

# fix(search): leave out each sender joined by OR in a mail search

[#13372](https://github.com/macro-inc/macro/pull/13372), merged 2026-12-03.

## Symptom

An email-only search with several negated senders joined by OR could omit mail that did not contain the literal word or.

## Root cause

The shared search semantics recognized grouped positive senders for the mail path but did not recognize grouped negated senders there.

## Fix

The Rust search parser and web operator reader classify grouped negative senders as mail exclusions. Their distinct names also count toward the existing name cap.

## How it was found

_not recorded_

## Prevention

`search-operators.test.ts`, `search_operators/test.rs`, and `simple_unified/test.rs` cover the shared parsing and email search behavior.

## Prior art

- [#13358](https://github.com/macro-inc/macro/pull/13358): Added grouped positive senders to the same mail grammar.
