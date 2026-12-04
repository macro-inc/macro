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
source: enriched
---

# fix(graphql-soup): forward team receipts to flat soup

[#5057](https://github.com/macro-inc/macro/pull/5057), merged 2026-07-21.

## Symptom

The flat GraphQL list omitted team-scoped foreign entities such as pull requests.

## Root cause

`graphql_soup/src/resolvers.rs` resolved a team access receipt only for requests asking for CRM scope or admin data. Other team-scoped entities also depended on that receipt.

## Fix

The resolver always runs the cached optional team extractor. It forwards the receipt to the flat list service when team membership exists.

## How it was found

_not recorded_

## Prevention

`crates/complete_graph/src/schema/test.rs` updates the GraphQL test harness to track team receipt forwarding for raw and frecency requests.

## Prior art

None found.
