---
pr: 5898
title: "fix(graphql): include shared email threads in direct loads"
date: 2026-08-25
area: "graphql"
crates:
  - "graphql_soup"
paths:
  - "crates/graphql_soup/src/loaders.rs"
  - "crates/graphql_soup/src/loaders/test.rs"
severity: user-facing
source: enriched
---

# fix(graphql): include shared email threads in direct loads

[#5898](https://github.com/macro-inc/macro/pull/5898), merged 2026-08-25.

## Symptom

Direct GraphQL loads could not resolve shared email threads.

## Root cause

`entity_filter_ast` in `loaders.rs` built an email thread ID filter without opting into shared email.

## Fix

Combine the thread ID predicate with `SharedEmailFilter::Include`. Direct loads can now match shared threads.

## How it was found

_not recorded_

## Prevention

Update `crates/graphql_soup/src/loaders/test.rs` for the shared email predicate.

## Prior art

None found.
