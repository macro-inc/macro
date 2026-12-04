---
pr: 5057
title: "fix(graphql-soup): forward team receipts to flat soup"
date: 2026-07-21
area: "graphql-soup"
crates:
  - "complete_graph"
  - "graphql_soup"
paths:
  - "crates/complete_graph/src/schema/test.rs"
  - "crates/graphql_soup/src/resolvers.rs"
severity: user-facing
source: backfilled
---

# fix(graphql-soup): forward team receipts to flat soup

[#5057](https://github.com/macro-inc/macro/pull/5057), merged 2026-07-21.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

This PR fixes the generated entity access receipt such that it mints one which has access to the team based foreign entities. This allows gql to return github prs from soup

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
